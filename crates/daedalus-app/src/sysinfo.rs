//! Process memory for the status bar: Linux reads /proc; macOS asks `ps`
//! and `sysctl`; Windows asks `tasklist` and PowerShell (the total once).
//! Slow on macOS/Windows (it starts a process): call it off the UI thread.

/// (resident MiB, total system MiB); zeros where unavailable.
pub fn memory_mb() -> (u64, u64) {
    #[cfg(target_os = "linux")]
    {
        // `VmRSS` is in KiB; statm counts pages, whose size is not always 4 KiB.
        let rss = std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("VmRSS:"))?
                    .split_whitespace()
                    .nth(1)?
                    .parse::<u64>()
                    .ok()
            })
            .map(|kb| kb / 1024)
            .unwrap_or(0);
        let total = std::fs::read_to_string("/proc/meminfo")
            .ok()
            .and_then(|s| {
                s.lines()
                    .find(|l| l.starts_with("MemTotal:"))?
                    .split_whitespace()
                    .nth(1)?
                    .parse::<u64>()
                    .ok()
            })
            .map(|kb| kb / 1024)
            .unwrap_or(0);
        (rss, total)
    }
    #[cfg(target_os = "macos")]
    {
        let pid = std::process::id().to_string();
        let rss = output("ps", &["-o", "rss=", "-p", &pid])
            .and_then(|o| parse_ps_rss_kb(&o))
            .map(|kb| kb / 1024)
            .unwrap_or(0);
        (rss, total_mb(|| output("sysctl", &["-n", "hw.memsize"])))
    }
    #[cfg(windows)]
    {
        let filter = format!("PID eq {}", std::process::id());
        let rss = output("tasklist", &["/FI", &filter, "/FO", "CSV", "/NH"])
            .and_then(|o| parse_tasklist_kb(&o))
            .map(|kb| kb / 1024)
            .unwrap_or(0);
        let total = total_mb(|| {
            output(
                "powershell",
                &[
                    "-NoProfile",
                    "-Command",
                    "(Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory",
                ],
            )
        });
        (rss, total)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        (0, 0)
    }
}

/// Run a short command and return its stdout (no console window on Windows).
#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
fn output(program: &str, args: &[&str]) -> Option<String> {
    let mut cmd = std::process::Command::new(program);
    cmd.args(args)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd.output().ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Total memory in MiB from a command printing bytes; asked once, then cached.
#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
fn total_mb(ask: impl FnOnce() -> Option<String>) -> u64 {
    static TOTAL: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *TOTAL.get_or_init(|| {
        ask()
            .and_then(|o| o.trim().parse::<u64>().ok())
            .map(|bytes| bytes / (1024 * 1024))
            .unwrap_or(0)
    })
}

/// `ps -o rss= -p PID` prints the resident size in KiB.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn parse_ps_rss_kb(out: &str) -> Option<u64> {
    out.trim().parse().ok()
}

/// `tasklist /FO CSV /NH`: `"daedalus.exe","1234","Console","1","123,456 K"`.
/// The last field is the working set in KiB, with locale digit grouping.
#[cfg_attr(not(windows), allow(dead_code))]
fn parse_tasklist_kb(out: &str) -> Option<u64> {
    let line = out.lines().find(|l| l.starts_with('"'))?;
    let last = line.trim().trim_end_matches('"').rsplit("\",\"").next()?;
    let digits: String = last.chars().filter(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// Toolchains for Project Structure › SDKs: path on PATH and the first line
/// of `--version` (each probed on its own thread, 6 s limit).
pub fn probe_sdks() -> Vec<daedalus_core::structure::Sdk> {
    use daedalus_core::structure::{SDK_TOOLS, Sdk, version_line};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    let handles: Vec<_> = SDK_TOOLS
        .iter()
        .map(|&(name, exe, flag)| {
            std::thread::spawn(move || {
                let Some(path) = daedalus_core::state::which(exe) else {
                    return Sdk {
                        name,
                        path: None,
                        version: String::new(),
                    };
                };
                let version = Command::new(&path)
                    .arg(flag)
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                    .ok()
                    .and_then(|mut child| {
                        let deadline = Instant::now() + Duration::from_secs(6);
                        loop {
                            match child.try_wait() {
                                Ok(Some(_)) => break,
                                Ok(None) if Instant::now() < deadline => {
                                    std::thread::sleep(Duration::from_millis(25))
                                }
                                _ => {
                                    let _ = child.kill();
                                    let _ = child.wait();
                                    return None;
                                }
                            }
                        }
                        let out = child.wait_with_output().ok()?;
                        let text = format!(
                            "{}\n{}",
                            String::from_utf8_lossy(&out.stdout),
                            String::from_utf8_lossy(&out.stderr)
                        );
                        Some(version_line(&text))
                    })
                    .unwrap_or_else(|| "unknown".into());
                Sdk {
                    name,
                    path: Some(path),
                    version,
                }
            })
        })
        .collect();
    handles.into_iter().filter_map(|h| h.join().ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ps_and_tasklist_output() {
        assert_eq!(parse_ps_rss_kb("  183044\n"), Some(183_044));
        assert_eq!(parse_ps_rss_kb(""), None);
        assert_eq!(
            parse_tasklist_kb("\"daedalus.exe\",\"4312\",\"Console\",\"1\",\"183,044 K\"\r\n"),
            Some(183_044)
        );
        // Other locales group with dots or spaces.
        assert_eq!(
            parse_tasklist_kb("\"daedalus.exe\",\"4312\",\"Console\",\"1\",\"183.044 K\""),
            Some(183_044)
        );
        assert_eq!(
            parse_tasklist_kb("INFO: No tasks are running which match the specified criteria."),
            None
        );
    }

    #[test]
    fn runs_a_command_and_reads_stdout() {
        if cfg!(unix) {
            assert_eq!(output("sh", &["-c", "echo 42"]).as_deref(), Some("42\n"));
            assert_eq!(output("sh", &["-c", "exit 3"]), None);
        }
        let (rss, total) = memory_mb();
        if cfg!(target_os = "linux") {
            assert!(rss > 0 && total >= rss);
        }
    }
}
