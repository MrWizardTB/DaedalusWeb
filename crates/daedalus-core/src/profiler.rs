//! Sampling profiler for the running program: CPU and memory from
//! `/proc`, and for JVM programs stack samples from `jcmd Thread.print`
//! aggregated into self / total time per method. Native programs get
//! per-thread CPU instead (no stack walking without perf privileges).

use std::collections::HashMap;

/// What the method table shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProfileMode {
    #[default]
    Unknown,
    /// Stack samples of Java / Kotlin threads.
    Jvm,
    /// Per-thread CPU of a native program.
    Threads,
}

/// One CPU / memory reading.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    /// Seconds since recording started.
    pub t: f32,
    /// Percent of one core (can exceed 100 with several threads).
    pub cpu: f32,
    pub rss_mb: f32,
}

// `Command` is `Eq`; ticks are only compared in tests and never hold NaN
// (CPU and memory readings are finite).
impl Eq for Tick {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MethodRow {
    pub name: String,
    /// Samples with this method on top of the stack.
    pub self_samples: u64,
    /// Samples with this method anywhere on the stack.
    pub total_samples: u64,
}

/// What a profiler thread reports each tick.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tick {
    pub sample: Option<Sample>,
    pub mode: Option<ProfileMode>,
    /// JVM: one stack per running thread, top frame first.
    pub stacks: Vec<Vec<String>>,
    /// Native: (thread name, CPU % since the last tick).
    pub threads: Vec<(String, f32)>,
    /// JVM heap (used MB, committed MB).
    pub heap: Option<(f32, f32)>,
    /// The program ended or could not be attached to.
    pub ended: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProfileState {
    pub recording: bool,
    pub target: String,
    pub mode: ProfileMode,
    pub samples: Vec<Sample>,
    pub stack_samples: u64,
    pub methods: HashMap<String, (u64, u64)>,
    /// (top frame, its caller) → samples, for the hot-spot hint.
    pub callers: HashMap<(String, String), u64>,
    pub threads: HashMap<String, f32>,
    pub heap: Option<(f32, f32)>,
    pub message: Option<String>,
}

impl ProfileState {
    pub fn elapsed(&self) -> f32 {
        self.samples.last().map_or(0.0, |s| s.t)
    }

    pub fn add(&mut self, tick: Tick) {
        if let Some(m) = tick.mode {
            self.mode = m;
        }
        if let Some(s) = tick.sample {
            self.samples.push(s);
            // Keep ~10 minutes at 10 Hz.
            if self.samples.len() > 6000 {
                self.samples.drain(..1000);
            }
        }
        for stack in &tick.stacks {
            self.stack_samples += 1;
            if let [top, caller, ..] = stack.as_slice() {
                *self
                    .callers
                    .entry((top.clone(), caller.clone()))
                    .or_insert(0) += 1;
            }
            let mut seen = std::collections::HashSet::new();
            for (i, frame) in stack.iter().enumerate() {
                let e = self.methods.entry(frame.clone()).or_insert((0, 0));
                if i == 0 {
                    e.0 += 1;
                }
                if seen.insert(frame) {
                    e.1 += 1;
                }
            }
        }
        for (name, cpu) in tick.threads {
            *self.threads.entry(name).or_insert(0.0) += cpu;
        }
        if tick.heap.is_some() {
            self.heap = tick.heap;
        }
        if let Some(why) = tick.ended {
            self.recording = false;
            self.message = Some(why);
        }
    }

    /// Rows of the table, hottest (self) first.
    pub fn rows(&self) -> Vec<MethodRow> {
        let mut rows: Vec<MethodRow> = match self.mode {
            ProfileMode::Jvm => self
                .methods
                .iter()
                .map(|(n, (s, t))| MethodRow {
                    name: n.clone(),
                    self_samples: *s,
                    total_samples: *t,
                })
                .collect(),
            _ => self
                .threads
                .iter()
                .map(|(n, c)| {
                    let v = (*c * 10.0) as u64;
                    MethodRow {
                        name: n.clone(),
                        self_samples: v,
                        total_samples: v,
                    }
                })
                .collect(),
        };
        rows.sort_by(|a, b| {
            b.self_samples
                .cmp(&a.self_samples)
                .then(b.total_samples.cmp(&a.total_samples))
                .then(a.name.cmp(&b.name))
        });
        rows
    }

    /// Denominator for percentages.
    pub fn total(&self) -> u64 {
        match self.mode {
            ProfileMode::Jvm => self.stack_samples.max(1),
            _ => (self.threads.values().sum::<f32>() * 10.0).max(1.0) as u64,
        }
    }

    /// One-line advice about the top self-time method, as in the artboard.
    pub fn hot_spot(&self) -> Option<String> {
        let rows = self.rows();
        let top = rows.first()?;
        let pct = top.self_samples * 100 / self.total();
        if pct < 5 {
            return None;
        }
        Some(match self.mode {
            ProfileMode::Jvm => {
                // The hot frame's most frequent direct caller.
                let caller = self
                    .callers
                    .iter()
                    .filter(|((callee, _), _)| *callee == top.name)
                    .max_by_key(|(_, n)| **n)
                    .map(|((_, c), _)| c.clone());
                match caller {
                    Some(c) => format!("{c} spends most time in {} ({pct}% of samples).", top.name),
                    None => format!("{} is the hottest method ({pct}% of samples).", top.name),
                }
            }
            _ => format!("Thread '{}' uses most of the CPU ({pct}%).", top.name),
        })
    }

    /// Plain-text report for Snapshot.
    pub fn report(&self) -> String {
        let mut out = format!(
            "daedalusIDEA profile: {}\nRecorded {:.1} s, mode {:?}, {} stack samples\n\n",
            self.target,
            self.elapsed(),
            self.mode,
            self.stack_samples
        );
        let total = self.total() as f64;
        out.push_str(&format!(
            "{:<48} {:>7} {:>7} {:>8}\n",
            "Method / thread", "Self", "Total", "Samples"
        ));
        for r in self.rows().iter().take(200) {
            out.push_str(&format!(
                "{:<48} {:>6.1}% {:>6.1}% {:>8}\n",
                r.name,
                r.self_samples as f64 * 100.0 / total,
                r.total_samples as f64 * 100.0 / total,
                r.total_samples
            ));
        }
        if let Some(h) = self.hot_spot() {
            out.push_str(&format!("\nHot spot: {h}\n"));
        }
        out
    }
}

/// JVM threads that are not the program's own work.
const JVM_SERVICE_THREADS: &[&str] = &[
    "Attach Listener",
    "Signal Dispatcher",
    "Reference Handler",
    "Finalizer",
    "Common-Cleaner",
    "Notification Thread",
    "Service Thread",
    "Monitor Deflation Thread",
    "DestroyJavaVM",
];

/// `pkg.sub.Class.method` → `Class.method` (Kotlin `MainKt.main` stays).
fn short_frame(f: &str) -> String {
    let f = f.split('(').next().unwrap_or(f);
    let mut parts: Vec<&str> = f.rsplitn(3, '.').collect();
    parts.truncate(2);
    parts.reverse();
    parts.join(".")
}

/// Stacks of RUNNABLE application threads from `jcmd <pid> Thread.print`.
pub fn parse_thread_dump(dump: &str) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    let mut name: Option<String> = None;
    let mut runnable = false;
    let mut frames: Vec<String> = Vec::new();
    let mut flush = |name: &Option<String>, runnable: bool, frames: &mut Vec<String>| {
        if runnable
            && !frames.is_empty()
            && name.as_deref().is_some_and(|n| {
                !JVM_SERVICE_THREADS.contains(&n) && !n.starts_with("C1 ") && !n.starts_with("C2 ")
            })
        {
            out.push(std::mem::take(frames));
        }
        frames.clear();
    };
    for line in dump.lines() {
        if let Some(rest) = line.strip_prefix('"') {
            flush(&name, runnable, &mut frames);
            name = rest.split('"').next().map(str::to_owned);
            runnable = false;
        } else if let Some(state) = line.trim().strip_prefix("java.lang.Thread.State:") {
            runnable = state.trim().starts_with("RUNNABLE");
        } else if let Some(frame) = line.trim().strip_prefix("at ") {
            frames.push(short_frame(frame));
        }
    }
    flush(&name, runnable, &mut frames);
    out
}

/// (used MB, committed MB) from `jcmd <pid> GC.heap_info`.
pub fn parse_heap_info(text: &str) -> Option<(f32, f32)> {
    // " garbage-first heap   total 262144K, used 23456K [0x…"
    let line = text
        .lines()
        .find(|l| l.contains(" total ") && l.contains("used "))?;
    let num = |key: &str| -> Option<f32> {
        let rest = line.split(key).nth(1)?.trim_start();
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        let v: f32 = digits.parse().ok()?;
        let unit = rest[digits.len()..].chars().next().unwrap_or('K');
        Some(match unit {
            'G' => v * 1024.0,
            'M' => v,
            _ => v / 1024.0,
        })
    };
    Some((num("used ")?, num("total ")?))
}

/// `utime + stime` (clock ticks) and the thread name from `/proc/<id>/stat`.
pub fn parse_stat(stat: &str) -> Option<(String, u64, u32)> {
    let open = stat.find('(')?;
    let close = stat.rfind(')')?;
    let name = stat[open + 1..close].to_owned();
    let fields: Vec<&str> = stat[close + 1..].split_whitespace().collect();
    // After ')': state ppid … utime is field 14 overall → index 11 here.
    let ppid: u32 = fields.get(1)?.parse().ok()?;
    let utime: u64 = fields.get(11)?.parse().ok()?;
    let stime: u64 = fields.get(12)?.parse().ok()?;
    Some((name, utime + stime, ppid))
}

impl crate::state::AppState {
    pub(crate) fn profiler_action(&mut self, action: crate::command::ProfilerAction) {
        use crate::command::{Command, ProfilerAction, WindowId};
        use crate::state::RunStatus;
        match action {
            ProfilerAction::Start => {
                if self.run.status != RunStatus::Running {
                    self.report("Start the program first (Run), or use Run › Profile", true);
                    return;
                }
                self.profile = ProfileState {
                    recording: true,
                    target: self.run.config_name.clone(),
                    ..Default::default()
                };
                self.effects.push(Command::ProfilerAttach);
            }
            ProfilerAction::Stop => {
                if self.profile.recording {
                    self.profile.recording = false;
                    self.profile.message = Some("Stopped".into());
                    self.effects.push(Command::ProfilerDetach);
                }
            }
            ProfilerAction::RunAndProfile => {
                if self.run.status == RunStatus::Running {
                    self.profiler_action(ProfilerAction::Start);
                } else {
                    self.start_run_pub();
                    if self.run.status == RunStatus::Running {
                        self.profiler_action(ProfilerAction::Start);
                    }
                }
                self.layout.bottom = Some(WindowId::Profiler);
            }
            ProfilerAction::Snapshot => {
                let Some(root) = self.project.root.clone() else {
                    return;
                };
                if self.profile.samples.is_empty() {
                    self.report("Nothing recorded yet", true);
                    return;
                }
                let dir = crate::edition::project_dir(&root).join("profiles");
                let name = format!("profile-{}.txt", crate::config::unix_now());
                let path = dir.join(name);
                let written = std::fs::create_dir_all(&dir)
                    .and_then(|_| std::fs::write(&path, self.profile.report()));
                match written {
                    Ok(()) => {
                        self.open_file(&path);
                        self.report(format!("Saved {}", path.display()), false);
                    }
                    Err(e) => self.report(format!("Cannot save the profile: {e}"), true),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DUMP: &str = r#"2026-11-28 10:00:00
Full thread dump OpenJDK 64-Bit Server VM (21.0.13+1):

"main" #1 [4242] prio=5 os_prio=0 cpu=812.11ms elapsed=1.02s tid=0x00007f nid=4242 runnable  [0x00007f]
   java.lang.Thread.State: RUNNABLE
	at java.util.ArrayDeque.removeFirst(java.base@21.0.13/ArrayDeque.java:362)
	at dev.maze.ThreadSolver.solve(ThreadSolver.kt:27)
	at dev.maze.MainKt.main(Main.kt:14)

"Reference Handler" #9 daemon prio=10 os_prio=0 tid=0x1 nid=12 waiting on condition
   java.lang.Thread.State: RUNNABLE
	at java.lang.ref.Reference.waitForReferencePendingList(java.base@21/Native Method)

"worker-1" #20 prio=5 tid=0x2 nid=13 waiting on condition
   java.lang.Thread.State: WAITING (parking)
	at jdk.internal.misc.Unsafe.park(java.base@21/Native Method)

"Attach Listener" #21 daemon prio=9 tid=0x3 nid=14 runnable
   java.lang.Thread.State: RUNNABLE
"#;

    #[test]
    fn thread_dumps_and_heap_info_parse() {
        let stacks = parse_thread_dump(DUMP);
        assert_eq!(
            stacks,
            [vec![
                "ArrayDeque.removeFirst".to_owned(),
                "ThreadSolver.solve".into(),
                "MainKt.main".into()
            ]]
        );
        assert_eq!(
            parse_heap_info(
                " garbage-first heap   total 430080K, used 145408K [0x0000000600000000, 0x0000000800000000)\n"
            ),
            Some((142.0, 420.0))
        );
        let (name, ticks, ppid) =
            parse_stat("4242 (java (main)) R 1 4242 0 0 -1 0 0 0 0 0 150 30 0 0").unwrap();
        assert_eq!((name.as_str(), ticks, ppid), ("java (main)", 180, 1));
    }

    #[test]
    fn aggregation_hot_spot_and_report() {
        let mut p = ProfileState {
            recording: true,
            target: "MazeApp".into(),
            ..Default::default()
        };
        let solve = |top: &str| {
            vec![
                top.to_owned(),
                "ThreadSolver.solve".into(),
                "MainKt.main".into(),
            ]
        };
        for i in 0..10 {
            p.add(Tick {
                mode: Some(ProfileMode::Jvm),
                sample: Some(Sample {
                    t: i as f32 * 0.1,
                    cpu: 98.0,
                    rss_mb: 140.0,
                }),
                stacks: vec![if i < 6 {
                    solve("ArrayDeque.removeFirst")
                } else {
                    solve("ThreadSolver.neighbours")
                }],
                ..Default::default()
            });
        }
        let rows = p.rows();
        assert_eq!(rows[0].name, "ArrayDeque.removeFirst");
        assert_eq!((rows[0].self_samples, rows[0].total_samples), (6, 6));
        let solve_row = rows
            .iter()
            .find(|r| r.name == "ThreadSolver.solve")
            .unwrap();
        assert_eq!((solve_row.self_samples, solve_row.total_samples), (0, 10));
        assert_eq!(
            p.hot_spot().unwrap(),
            "ThreadSolver.solve spends most time in ArrayDeque.removeFirst (60% of samples)."
        );
        assert!(p.report().contains("ArrayDeque.removeFirst"));
        p.add(Tick {
            ended: Some("Program exited".into()),
            ..Default::default()
        });
        assert!(!p.recording);
    }
}
