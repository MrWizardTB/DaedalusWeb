//! The profiler's sampling thread: every 100 ms it reads CPU time and
//! resident memory of the run's process tree from `/proc`; for a JVM it
//! also takes a `jcmd Thread.print` stack sample every 300 ms and the heap
//! every 2 s; for a native program, per-thread CPU.

use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use daedalus_core::profiler::{self, ProfileMode, Sample, Tick};

/// Clock ticks per second of `/proc/*/stat` times (USER_HZ, 100 on Linux).
const CLK_TCK: f32 = 100.0;
const TICK: Duration = Duration::from_millis(100);

pub struct Sampler {
    stop: Arc<AtomicBool>,
}

impl Sampler {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for Sampler {
    fn drop(&mut self) {
        self.stop();
    }
}

/// `pid` and all its descendants.
fn process_tree(pid: u32) -> Vec<u32> {
    let mut parent: HashMap<u32, u32> = HashMap::new();
    if let Ok(rd) = std::fs::read_dir("/proc") {
        for e in rd.flatten() {
            let Ok(p) = e.file_name().to_string_lossy().parse::<u32>() else {
                continue;
            };
            if let Ok(stat) = std::fs::read_to_string(format!("/proc/{p}/stat"))
                && let Some((_, _, ppid)) = profiler::parse_stat(&stat)
            {
                parent.insert(p, ppid);
            }
        }
    }
    let mut tree = vec![pid];
    let mut i = 0;
    while i < tree.len() {
        let cur = tree[i];
        tree.extend(parent.iter().filter(|(_, pp)| **pp == cur).map(|(c, _)| *c));
        i += 1;
    }
    tree
}

fn rss_mb(pid: u32) -> f32 {
    std::fs::read_to_string(format!("/proc/{pid}/status"))
        .ok()
        .and_then(|s| {
            s.lines()
                .find_map(|l| l.strip_prefix("VmRSS:"))
                .and_then(|v| v.trim().trim_end_matches("kB").trim().parse::<f32>().ok())
        })
        .map_or(0.0, |kb| kb / 1024.0)
}

fn comm(pid: u32) -> String {
    std::fs::read_to_string(format!("/proc/{pid}/comm"))
        .unwrap_or_default()
        .trim()
        .to_owned()
}

/// CPU ticks of each thread of `pid`: (tid, name, ticks).
fn threads(pid: u32) -> Vec<(u32, String, u64)> {
    let Ok(rd) = std::fs::read_dir(format!("/proc/{pid}/task")) else {
        return Vec::new();
    };
    rd.flatten()
        .filter_map(|e| {
            let tid: u32 = e.file_name().to_string_lossy().parse().ok()?;
            let stat = std::fs::read_to_string(e.path().join("stat")).ok()?;
            let (name, ticks, _) = profiler::parse_stat(&stat)?;
            Some((tid, name, ticks))
        })
        .collect()
}

fn jcmd(jcmd: &Path, pid: u32, what: &str) -> Option<String> {
    let out = daedalus_core::lsp::tool_command(jcmd)
        .args([pid.to_string().as_str(), what])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn find_jcmd() -> Option<std::path::PathBuf> {
    let on_path = std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|d| d.join("jcmd"))
        .find(|p| p.is_file());
    on_path.or_else(|| {
        let home = std::env::var_os("JAVA_HOME")?;
        Some(Path::new(&home).join("bin/jcmd")).filter(|p| p.is_file())
    })
}

/// Start sampling `pid`; `send` gets one [`Tick`] per sample.
pub fn start(pid: u32, send: impl Fn(Tick) + Send + 'static) -> std::io::Result<Sampler> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    std::thread::Builder::new()
        .name("daedalus-profiler".into())
        .spawn(move || run(pid, &flag, &send))?;
    Ok(Sampler { stop })
}

fn run(pid: u32, stop: &AtomicBool, send: &dyn Fn(Tick)) {
    let started = Instant::now();
    let jcmd_path = find_jcmd();
    let mut last_ticks: Option<(Instant, u64)> = None;
    let mut last_threads: HashMap<u32, u64> = HashMap::new();
    let mut jvm: Option<u32> = None;
    let mut n = 0u64;
    let mut announced = false;
    while !stop.load(Ordering::Relaxed) {
        if !Path::new(&format!("/proc/{pid}")).exists() {
            send(Tick {
                ended: Some("The program exited".into()),
                ..Default::default()
            });
            return;
        }
        let tree = process_tree(pid);
        if jvm.is_none() {
            jvm = tree.iter().copied().find(|p| comm(*p) == "java");
        }
        let mut tick = Tick::default();
        if !announced || n.is_multiple_of(50) {
            tick.mode = Some(match (jvm, &jcmd_path) {
                (Some(_), Some(_)) => ProfileMode::Jvm,
                _ => ProfileMode::Threads,
            });
            announced = true;
        }
        let now = Instant::now();
        let ticks: u64 = tree
            .iter()
            .filter_map(|p| std::fs::read_to_string(format!("/proc/{p}/stat")).ok())
            .filter_map(|s| profiler::parse_stat(&s).map(|(_, t, _)| t))
            .sum();
        let rss: f32 = tree.iter().map(|p| rss_mb(*p)).sum();
        if let Some((at, before)) = last_ticks {
            let dt = now.duration_since(at).as_secs_f32().max(0.001);
            let cpu = ticks.saturating_sub(before) as f32 / CLK_TCK / dt * 100.0;
            tick.sample = Some(Sample {
                t: started.elapsed().as_secs_f32(),
                cpu,
                rss_mb: rss,
            });
        }
        last_ticks = Some((now, ticks));

        match (jvm, &jcmd_path) {
            (Some(j), Some(path)) => {
                if n.is_multiple_of(3)
                    && let Some(dump) = jcmd(path, j, "Thread.print")
                {
                    tick.stacks = profiler::parse_thread_dump(&dump);
                }
                if n.is_multiple_of(20)
                    && let Some(h) = jcmd(path, j, "GC.heap_info")
                {
                    tick.heap = profiler::parse_heap_info(&h);
                }
            }
            _ => {
                let mut now_threads = HashMap::new();
                for p in &tree {
                    for (tid, name, t) in threads(*p) {
                        if let Some(before) = last_threads.get(&tid) {
                            let cpu =
                                t.saturating_sub(*before) as f32 / CLK_TCK / TICK.as_secs_f32()
                                    * 100.0;
                            if cpu > 0.0 {
                                tick.threads.push((name, cpu));
                            }
                        }
                        now_threads.insert(tid, t);
                    }
                }
                last_threads = now_threads;
            }
        }
        send(tick);
        n += 1;
        let spent = now.elapsed();
        if spent < TICK {
            std::thread::sleep(TICK - spent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Profiles a real Java program when a JDK is installed.
    /// `cargo test -p daedalus-app -- --ignored profiles_a_jvm`
    #[test]
    #[ignore]
    fn profiles_a_jvm_program() {
        let Some(_) = find_jcmd() else {
            eprintln!("no JDK; skipping");
            return;
        };
        let dir = std::env::temp_dir().join(format!("daedalus-prof-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("Busy.java"),
            "public class Busy {\n  static long spin(long n) { long s = 0; for (long i = 0; i < n; i++) s += i % 7; return s; }\n  public static void main(String[] a) { long t = 0; long end = System.currentTimeMillis() + 6000; while (System.currentTimeMillis() < end) t += spin(5_000_000); System.out.println(t); }\n}\n",
        )
        .unwrap();
        assert!(
            daedalus_core::lsp::tool_command("javac")
                .arg("Busy.java")
                .current_dir(&dir)
                .status()
                .unwrap()
                .success()
        );
        let mut child = daedalus_core::lsp::tool_command("java")
            .args(["-cp", ".", "Busy"])
            .current_dir(&dir)
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let state = Arc::new(Mutex::new(daedalus_core::profiler::ProfileState::default()));
        let s2 = state.clone();
        let sampler = start(child.id(), move |t| s2.lock().unwrap().add(t)).unwrap();
        std::thread::sleep(Duration::from_secs(4));
        sampler.stop();
        let _ = child.kill();
        let _ = child.wait();
        let p = state.lock().unwrap();
        let rows = p.rows();
        eprintln!(
            "mode {:?}, {} stacks, top {:?}, cpu {:?}, heap {:?}",
            p.mode,
            p.stack_samples,
            rows.iter().take(3).collect::<Vec<_>>(),
            p.samples.last(),
            p.heap
        );
        assert_eq!(p.mode, ProfileMode::Jvm);
        assert!(p.stack_samples > 3);
        assert!(
            rows.iter().take(3).any(|r| r.name == "Busy.spin"),
            "{rows:?}"
        );
        assert!(p.samples.iter().any(|s| s.cpu > 50.0), "busy loop uses CPU");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn samples_a_native_process() {
        let mut child = daedalus_core::lsp::tool_command("sh")
            .args(["-c", "i=0; while [ $i -lt 4000000 ]; do i=$((i+1)); done"])
            .spawn()
            .unwrap();
        let state = Arc::new(Mutex::new(daedalus_core::profiler::ProfileState::default()));
        let s2 = state.clone();
        let sampler = start(child.id(), move |t| s2.lock().unwrap().add(t)).unwrap();
        std::thread::sleep(Duration::from_millis(900));
        sampler.stop();
        let _ = child.kill();
        let _ = child.wait();
        let p = state.lock().unwrap();
        assert_eq!(p.mode, ProfileMode::Threads);
        assert!(p.samples.len() >= 5, "{}", p.samples.len());
        assert!(
            p.samples.iter().any(|s| s.cpu > 30.0 && s.rss_mb > 0.0),
            "{:?}",
            p.samples
        );
        assert!(p.rows().iter().any(|r| r.name == "sh"), "{:?}", p.rows());
    }
}
