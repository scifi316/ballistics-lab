//! Runs on disk, the queue, and the speed search. Every run is calculated in its own process, so a crash cannot take the window down.
use crate::{log::{self, about, Level}, model::*, record::*, state};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::{collections::{HashMap, VecDeque}, path::{Path, PathBuf}, process::{Child, Command}, sync::{Arc, Mutex}, time::{Duration, SystemTime}};

#[derive(Clone, Debug, Default, Serialize, Deserialize)] #[serde(default)]
pub struct Point { pub v: f64, pub vr: f64, pub verdict: String, pub bulge: f64, pub run: String }
#[derive(Clone, Debug, Default, Serialize, Deserialize)] #[serde(default)]
pub struct Limit { pub points: Vec<Point>, pub status: String, pub note: Option<String>, pub limit: Option<f64>, pub spread: Option<f64> }
#[derive(Clone, Debug, Default)]
pub struct Summary { pub example: bool, pub id: String, pub name: String, pub search: bool, pub parent: Option<String>, pub created: f64, pub status: String, pub progress: f64, pub result: Option<Outcome>, pub limit: Option<Limit>, pub error: Option<String>, pub frames: usize, pub areal: f64, pub weight: f64, pub wall: f64, /// size of the run's folder on disk
    pub bytes: u64, pub standoff: f64, pub dx: f64, /// armor from front to back with gaps, mm
    pub thick: f64, /// most memory the calculation held, and memory of its data on the card
    pub ram: u64, pub vram: u64, /// size of the state it can go on from, 0 = none
    pub state: u64, /// simulated time, us
    pub t: f64, pub tries: u32, pub health: crate::sim::Health }
/// states of finished runs are kept up to this size in total, the newest first
const KEEP: u64 = 15 << 30;

#[derive(Default)] struct Now { queue: VecDeque<String>, cur: Option<String>, parent: Option<String>, child: Option<Child> }
pub struct Store { pub dir: PathBuf, examples: PathBuf, now: Mutex<Now>, pub runs: Mutex<Vec<Summary>>, cache: Mutex<HashMap<String, (SystemTime, Meta)>>, sizes: Mutex<HashMap<String, (Option<SystemTime>, u64)>>, cfgs: Mutex<HashMap<String, Config>>, wake: Mutex<Option<egui::Context>> }

fn now() -> f64 { SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_secs_f64() }
fn json<T: for<'a> Deserialize<'a>>(p: &Path) -> Option<T> { for _ in 0..10 { match std::fs::read(p) { Ok(b) => match serde_json::from_slice(&b) { Ok(v) => return Some(v), Err(_) => std::thread::sleep(Duration::from_millis(15)) }, Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None, Err(_) => std::thread::sleep(Duration::from_millis(15)) } } None }

fn thick(l: &[Layer]) -> f64 { l.iter().enumerate().map(|(i, l)| l.t + if i > 0 { l.gap } else { 0.0 }).sum() }

impl Store {
    /// the process that is calculating
    pub fn solver(&self) -> Option<u32> { self.now.lock().unwrap().child.as_ref().map(Child::id) }
    pub fn open(dir: PathBuf, examples: PathBuf) -> Arc<Store> {
        let _ = std::fs::create_dir_all(&dir); let s = Arc::new(Store { dir, examples, now: Default::default(), runs: Default::default(), cache: Default::default(), sizes: Default::default(), cfgs: Default::default(), wake: Default::default() }); s.scan();
        let a = s.clone(); std::thread::spawn(move || a.work()); let a = s.clone(); std::thread::spawn(move || loop { std::thread::sleep(Duration::from_millis(700)); if a.scan() { if let Some(c) = &*a.wake.lock().unwrap() { c.request_repaint() } } }); s
    }
    /// folder of a run or an example
    pub fn at(&self, id: &str) -> PathBuf { let d = self.dir.join(id); if d.exists() { d } else { self.examples.join(id) } }
    pub fn attach(&self, c: egui::Context) { *self.wake.lock().unwrap() = Some(c) }
    pub fn config(&self, id: &str) -> Option<Config> { if let Some(c) = self.cfgs.lock().unwrap().get(id) { return Some(c.clone()) } let c: Config = json(&self.at(id).join("config.json"))?; self.cfgs.lock().unwrap().insert(id.into(), c.clone()); Some(c) }
    pub fn add(&self, cfg: &Config) -> Result<String> { let id = self.create(cfg.clone())?; self.runs.lock().unwrap().insert(0, Summary { id: id.clone(), name: cfg.name.clone(), search: cfg.kind == "limit", created: now(), status: "queued".into(), standoff: cfg.standoff, dx: cfg.dx, thick: thick(&cfg.layers), ..Default::default() }); self.now.lock().unwrap().queue.push_back(id.clone()); about(&id, Level::Info, format!("Added to the queue: {}", cfg.name)); Ok(id) }
    fn create(&self, mut cfg: Config) -> Result<String> { let mut n = (now() * 1e6) as u64; let id = loop { let id = format!("{:010x}", (n ^ (n >> 13)).wrapping_mul(0x9E3779B97F4A7C15) >> 24 & 0xff_ffff_ffff); if !self.dir.join(&id).exists() { break id } n += 1 }; let d = self.dir.join(&id); std::fs::create_dir_all(&d)?; cfg.created = now(); std::fs::write(d.join("config.json"), serde_json::to_vec(&cfg)?)?; Ok(id) }
    /// saves the running simulation and stops calculating it; it can go on later
    pub fn pause(&self, id: &str) { let n = self.now.lock().unwrap(); if n.cur.as_deref() == Some(id) && n.parent.is_none() { let _ = std::fs::write(self.dir.join(id).join("pause"), ""); about(id, Level::Info, "Pausing"); } }
    /// for closing the window: pauses what is running; waiting runs stay as they are
    pub fn pause_all(&self) -> bool { let c = { let mut n = self.now.lock().unwrap(); n.queue.clear(); if n.parent.is_some() { None } else { n.cur.clone() } }; if let Some(c) = &c { self.pause(c) } c.is_some() }
    /// a speed search is running; it cannot be paused
    pub fn hunting(&self) -> bool { self.now.lock().unwrap().parent.is_some() }
    /// what is being calculated and what waits, in order
    pub fn waiting(&self) -> Vec<String> { let n = self.now.lock().unwrap(); n.cur.iter().chain(&n.queue).cloned().collect() }
    /// puts a run back in the queue after an update: from its saved state, or from the start if it has none
    pub fn go_on(&self, id: &str) -> Result<()> { let d = self.dir.join(id); if d.join(state::FILE).exists() { if crate::player::read_meta(&d).is_ok_and(|m| m.result.is_some()) { return Ok(()) } return self.resume(id, None) } self.config(id).ok_or(anyhow::anyhow!("The run's settings are missing"))?; self.now.lock().unwrap().queue.push_back(id.into()); Ok(()) }
    /// Goes on with a paused run, or with a finished one for `more` microseconds.
    pub fn resume(&self, id: &str, more: Option<f64>) -> Result<()> {
        let d = self.dir.join(id); { let n = self.now.lock().unwrap(); if n.cur.as_deref() == Some(id) || n.queue.iter().any(|q| q == id) { anyhow::bail!("This run is already being calculated") } } if !d.join(state::FILE).exists() { anyhow::bail!("This run has no saved state to go on from") }
        let mut m = crate::player::read_meta(&d)?; let mut c = self.config(id).ok_or(anyhow::anyhow!("The run's settings are missing"))?;
        if let (Some(more), Some(r)) = (more, &m.result) { let (end, t0) = (m.frames.last().map_or(0.0, |f| f.t), r.shots.last().and_then(|s| s.t0).unwrap_or(0.0)); if end - t0 + more > LONGEST { anyhow::bail!("A run can be at most {LONGEST:.0} µs long") } c.run = Some(((end - t0 + more) * 10.0).round() / 10.0); std::fs::write(d.join("config.json"), serde_json::to_vec(&c)?)?; self.cfgs.lock().unwrap().insert(id.into(), c); }
        m.status = "paused".into(); m.result = None; std::fs::write(d.join("meta.tmp"), serde_json::to_vec(&m)?)?; std::fs::rename(d.join("meta.tmp"), d.join("meta.json"))?; for f in ["pause", "cancel", "error.txt"] { let _ = std::fs::remove_file(d.join(f)); }
        self.now.lock().unwrap().queue.push_back(id.into()); if let Some(r) = self.runs.lock().unwrap().iter_mut().find(|r| r.id == id) { r.status = "queued".into(); r.result = None } about(id, Level::Info, "Continuing"); Ok(())
    }
    /// frees the space of the oldest saved states; those of paused runs always stay
    fn trim(&self) { let mut sum = 0; for r in self.runs.lock().unwrap().iter().filter(|r| r.state > 0 && r.status == "done") { sum += r.state; if sum > KEEP { self.forget(&r.id) } } }
    pub fn forget(&self, id: &str) { let _ = std::fs::remove_file(self.dir.join(id).join(state::FILE)); self.sizes.lock().unwrap().remove(id); }
    pub fn busy(&self) -> bool { let n = self.now.lock().unwrap(); n.cur.is_some() || !n.queue.is_empty() }
    pub fn cancel(&self, id: &str) { about(id, Level::Info, "Stopping"); let mut n = self.now.lock().unwrap(); let _ = std::fs::write(self.dir.join(id).join("cancel"), ""); if n.parent.as_deref() == Some(id) { if let Some(c) = &n.cur { let _ = std::fs::write(self.dir.join(c).join("cancel"), ""); } } n.queue.retain(|q| q != id) }
    pub fn stop_all(&self) { let mut n = self.now.lock().unwrap(); n.queue.clear(); if let Some(c) = &mut n.child { let _ = c.kill(); } }
    pub fn delete(&self, id: &str) -> Result<()> { { let n = self.now.lock().unwrap(); if n.cur.as_deref() == Some(id) || n.queue.iter().any(|q| q == id) { anyhow::bail!("Stop this run first") } } if id.len() != 10 || !id.bytes().all(|b| b.is_ascii_hexdigit()) { anyhow::bail!("Unknown run") } if let Err(e) = std::fs::remove_dir_all(self.dir.join(id)) { about(id, Level::Error, format!("Could not delete the run: {e}")); return Err(e.into()) } about(id, Level::Info, "Deleted"); self.cfgs.lock().unwrap().remove(id); self.cache.lock().unwrap().remove(id); self.runs.lock().unwrap().retain(|r| r.id != id); Ok(()) }

    fn execute(&self, id: &str, parent: Option<&str>) -> Option<Outcome> {
        let d = self.dir.join(id); if d.join("cancel").exists() { return None }
        let run = || -> Result<bool> {
            let log = std::fs::File::create(d.join("log.txt"))?; let mut c = Command::new(std::env::current_exe()?); c.arg("run").arg(d.join("config.json")).arg(&d).args(d.join(state::FILE).exists().then_some("--resume")).stdout(log.try_clone()?).stderr(log);
            #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); }
            { let mut n = self.now.lock().unwrap(); n.child = Some(c.spawn()?); n.cur = Some(id.into()); n.parent = parent.map(Into::into); }
            let mut read = 0; // hand on what the calculation says, line by line
            let mut hear = |all: bool| { use std::io::{Read, Seek}; let Ok(mut f) = std::fs::File::open(d.join("log.txt")) else { return }; if f.seek(std::io::SeekFrom::Start(read)).is_err() { return } let mut b = vec![]; if f.read_to_end(&mut b).is_err() { return } let n = if all { b.len() } else { b.iter().rposition(|c| *c == b'\n').map_or(0, |i| i + 1) }; read += n as u64; let t = String::from_utf8_lossy(&b[..n]); for l in t.lines() { log::line(id, l) } if n > 0 { if let Some(c) = &*self.wake.lock().unwrap() { c.request_repaint() } } };
            loop { std::thread::sleep(Duration::from_millis(60)); hear(false); let end = { let mut n = self.now.lock().unwrap(); n.child.as_mut().unwrap().try_wait()? }; if let Some(s) = end { hear(true); return Ok(s.success()) } }
        };
        let r = run(); { let mut n = self.now.lock().unwrap(); n.child = None; n.cur = None; n.parent = None; } let _ = std::fs::remove_file(d.join("pause"));
        if let Err(e) = &r { about(id, Level::Error, format!("The calculation could not start: {e:#}")) }
        if !matches!(r, Ok(true)) && !d.join("error.txt").exists() { about(id, Level::Error, "The calculation stopped unexpectedly"); let _ = std::fs::write(d.join("error.txt"), "The calculation stopped unexpectedly. See log.txt in the run's folder."); }
        json::<Meta>(&d.join("meta.json")).and_then(|m| m.result)
    }
    /// Halves a speed range until it knows where shot 1 starts to go through.
    fn search(&self, id: &str, cfg: &Config) -> Result<()> {
        let d = self.dir.join(id); let (mut lo, mut hi) = (cfg.vlo.unwrap_or(100.0), cfg.vhi.unwrap_or(800.0)); let mut l = Limit { status: "running".into(), ..Default::default() }; let put = |l: &Limit| std::fs::write(d.join("limit.json"), serde_json::to_vec(l).unwrap()); put(&l)?; let mut base = cfg.clone(); base.normalize();
        for i in 0..cfg.steps.unwrap_or(8.0) as usize {
            if d.join("cancel").exists() { l.status = "cancelled".into(); return Ok(put(&l)?) }
            let v = (if i == 0 { hi } else if i == 1 { lo } else { (lo + hi) / 2.0 } * 10.0f64).round() / 10.0; let v = if i < 2 { [hi, lo][i] } else { v };
            let c = Config { v, shots: vec![Shot { v: Some(v), delay: None, ..base.shots[0].clone() }], kind: "run".into(), parent: Some(id.into()), name: format!("{} @ {v:.0}", cfg.name), solid: 0.0, head: None, run: None, ..base.clone() }; let rid = self.create(c)?;
            let Some(r) = self.execute(&rid, Some(id)) else { l.status = "error".into(); return Ok(put(&l)?) }; let r = r.worst; if r.verdict == "cancelled" { l.status = "cancelled".into(); return Ok(put(&l)?) } let p = r.verdict == "perforated"; l.points.push(Point { v, vr: r.vr, verdict: r.verdict, bulge: r.bulge, run: rid }); put(&l)?;
            if i == 0 && !p { l.status = "done".into(); l.note = Some(format!("Not perforated at {v:.0} m/s, the top of the range")); return Ok(put(&l)?) }
            if i == 1 && p { l.status = "done".into(); l.note = Some(format!("Perforated at {v:.0} m/s, the bottom of the range")); return Ok(put(&l)?) }
            if i > 1 { if p { hi = v } else { lo = v } }
        }
        l.status = "done".into(); l.limit = Some((lo + hi) / 2.0); l.spread = Some((hi - lo) / 2.0); Ok(put(&l)?)
    }
    fn work(&self) { loop { let id = self.now.lock().unwrap().queue.pop_front(); let Some(id) = id else { std::thread::sleep(Duration::from_millis(100)); continue }; let Some(c) = self.config(&id) else { continue }; let r = if c.kind == "limit" { self.now.lock().unwrap().parent = Some(id.clone()); self.search(&id, &c) } else { self.execute(&id, None); Ok(()) }; if let Err(e) = r { about(&id, Level::Error, e.to_string()); let _ = std::fs::write(self.dir.join(&id).join("error.txt"), e.to_string()); } self.scan(); self.trim(); } }

    /// Re-reads what changed; true if anything did.
    fn scan(&self) -> bool {
        let Ok(rd) = std::fs::read_dir(&self.dir) else { return false }; let (queue, cur, par) = { let n = self.now.lock().unwrap(); (n.queue.clone(), n.cur.clone(), n.parent.clone()) }; let mut out = vec![];
        for (e, example) in rd.flatten().map(|e| (e, false)).chain(std::fs::read_dir(&self.examples).into_iter().flatten().flatten().map(|e| (e, true))) {
            let d = e.path(); if !d.is_dir() { continue } let id = e.file_name().to_string_lossy().to_string(); let Some(c) = self.config(&id) else { continue };
            let mp = d.join("meta.json"); let tm = std::fs::metadata(&mp).and_then(|m| m.modified()).ok();
            let m = tm.and_then(|t| { let mut ca = self.cache.lock().unwrap(); if ca.get(&id).is_none_or(|x| x.0 != t) { let mut m: Meta = match json(&mp) { Some(m) => m, None if t.elapsed().is_ok_and(|e| e.as_secs() > 5) => Meta::default(), None => return None }; let n = m.frames.len(); m.xs = m.frames.last().map_or(0.0, |f| f.t); m.frames.clear(); m.n = n; // the summary keeps the simulated time in xs
                m.materials.clear(); ca.insert(id.clone(), (t, m)); } ca.get(&id).map(|x| x.1.clone()) });
            // the folder only grows while the run is being calculated, so its size is looked up again when the summary file changes
            let bytes = { let mut z = self.sizes.lock().unwrap(); match z.get(&id) { Some(q) if q.0 == tm && cur.as_deref() != Some(&id) => q.1, _ => { let n = std::fs::read_dir(&d).into_iter().flatten().flatten().filter_map(|f| f.metadata().ok()).filter(|m| m.is_file()).map(|m| m.len()).sum(); z.insert(id.clone(), (tm, n)); n } } };
            let limit: Option<Limit> = if c.kind == "limit" { json(&d.join("limit.json")) } else { None }; let error = std::fs::read_to_string(d.join("error.txt")).ok(); let live = cur.as_deref() == Some(&id) || par.as_deref() == Some(&id); let done = m.as_ref().is_some_and(|m| m.result.is_some());
            let state = std::fs::metadata(d.join(state::FILE)).map_or(0, |m| m.len()); let st = if example && !done { "example" } else if error.is_some() { "error" } else if queue.contains(&id) { "queued" } else if live { "running" } else if done { "done" } else if state > 0 { "paused" } else if d.join("cancel").exists() { "cancelled" } else if let Some(l) = &limit { if l.status == "running" { "interrupted" } else { &l.status } } else { "interrupted" }.to_string();
            let m = m.unwrap_or_default(); out.push(Summary { bytes, example, id, name: c.name.clone(), search: c.kind == "limit", parent: c.parent.clone(), created: c.created, status: st, progress: m.progress, result: m.result, limit, error, frames: m.n, areal: m.areal, weight: m.weight, wall: m.wall, standoff: c.standoff, dx: c.dx, thick: thick(&c.layers), ram: m.ram, vram: m.vram, state, t: m.xs, tries: m.tries, health: m.health });
        }
        // a speed search takes the room and time of all its shots
        for i in 0..out.len() { if out[i].search { let id = out[i].id.clone(); let (b, w) = out.iter().filter(|q| q.parent.as_deref() == Some(&id)).fold((0, 0.0), |a, q| (a.0 + q.bytes, a.1 + q.wall)); out[i].bytes += b; out[i].wall = w } }
        out.sort_by(|a, b| a.example.cmp(&b.example).then(if a.example { a.id.cmp(&b.id) } else { b.created.total_cmp(&a.created) })); let mut r = self.runs.lock().unwrap(); let key = |v: &[Summary]| v.iter().map(|s| (s.id.clone(), s.status.clone(), s.frames, s.bytes, s.state, s.limit.as_ref().map_or(0, |l| l.points.len()))).collect::<Vec<_>>(); let ch = key(&r) != key(&out); *r = out; ch
    }
}
