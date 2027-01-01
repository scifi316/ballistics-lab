//! Messages for the developer console. The calculation runs in a process of its own and writes them to log.txt in the run's folder; the window reads them from there.
use std::{collections::VecDeque, io::Write, path::PathBuf, sync::{atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}, Mutex}, time::{Duration, SystemTime, UNIX_EPOCH}};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)] pub enum Level { Info, Warning, Error }
impl Level { pub fn name(self) -> &'static str { ["Info", "Warning", "Error"][self as usize] } }
#[derive(Clone)] pub struct Entry { pub time: f64, pub level: Level, /// a run's id, or empty for the app itself
    pub run: String, pub text: String }

const KEEP: usize = 5000;
static CHILD: AtomicBool = AtomicBool::new(false);
static COUNT: AtomicU64 = AtomicU64::new(0);
static FILE: Mutex<Option<PathBuf>> = Mutex::new(None);
pub static ALL: Mutex<VecDeque<Entry>> = Mutex::new(VecDeque::new());

fn now() -> f64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO).as_secs_f64() }
/// in the process that calculates: messages go to its standard output
pub fn child() { CHILD.store(true, Relaxed) }
/// in the window: messages are also kept in this file, up to about 2 MB
pub fn keep(p: PathBuf) { if std::fs::metadata(&p).is_ok_and(|m| m.len() > 2_000_000) { let _ = std::fs::rename(&p, p.with_extension("old.txt")); } *FILE.lock().unwrap() = Some(p) }
/// grows with every message
pub fn count() -> u64 { COUNT.load(Relaxed) }

pub fn say(level: Level, text: impl Into<String>) { if CHILD.load(Relaxed) { println!("{}|{:.3}|{}", level.name(), now(), text.into().replace('\n', " ")); let _ = std::io::stdout().flush(); } else { add(level, now(), "", text.into()) } }
pub fn about(run: &str, level: Level, text: impl Into<String>) { add(level, now(), run, text.into()) }
fn add(level: Level, time: f64, run: &str, text: String) {
    if let Some(p) = &*FILE.lock().unwrap() { if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) { let _ = writeln!(f, "{} {:7} {run:10} {text}", stamp(time, true), level.name()); } }
    let mut a = ALL.lock().unwrap(); if a.len() >= KEEP { a.pop_front(); } a.push_back(Entry { time, level, run: run.into(), text }); COUNT.fetch_add(1, Relaxed);
}
/// A line from a calculation. Anything that was not written by `say` is a crash report.
pub fn line(run: &str, l: &str) {
    let l = l.trim_end(); if l.is_empty() || l.starts_with("note: run with") { return } let mut p = l.splitn(3, '|'); let level = match p.next() { Some("Info") => Level::Info, Some("Warning") => Level::Warning, Some("Error") => Level::Error, _ => return add(Level::Error, now(), run, l.into()) };
    match (p.next().and_then(|t| t.parse().ok()), p.next()) { (Some(t), Some(x)) => add(level, t, run, x.into()), _ => add(Level::Error, now(), run, l.into()) }
}

#[repr(C)] #[derive(Default)] struct Clock { year: u16, month: u16, weekday: u16, day: u16, hour: u16, minute: u16, second: u16, ms: u16 }
#[link(name = "kernel32")] extern "system" { fn FileTimeToSystemTime(f: *const u64, s: *mut Clock) -> i32; fn SystemTimeToTzSpecificLocalTime(z: *const std::ffi::c_void, a: *const Clock, b: *mut Clock) -> i32; }
/// local time of day, with the date if asked
pub fn stamp(t: f64, date: bool) -> String { let f = (t * 1e7) as u64 + 116_444_736_000_000_000; let (mut u, mut c) = (Clock::default(), Clock::default()); unsafe { FileTimeToSystemTime(&f, &mut u); SystemTimeToTzSpecificLocalTime(std::ptr::null(), &u, &mut c); } let h = format!("{:02}:{:02}:{:02}", c.hour, c.minute, c.second); if date { format!("{}-{:02}-{:02} {h}", c.year, c.month, c.day) } else { h } }

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn lines_are_read_back() { line("t1", "Warning|12.5|a|b"); line("t1", "thread 'main' panicked"); let a = ALL.lock().unwrap(); let q: Vec<_> = a.iter().filter(|e| e.run == "t1").collect(); assert_eq!((q[0].level, q[0].time, q[0].text.as_str()), (Level::Warning, 12.5, "a|b")); assert_eq!(q[1].level, Level::Error); }
}
