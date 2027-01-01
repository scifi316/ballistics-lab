//! Reads recordings, including those of the earlier web version, and keeps decoded frames in memory.
use crate::record::{decode, Meta};
use anyhow::{bail, Context, Result};
use std::{collections::{BTreeMap, HashSet}, io::Read, path::{Path, PathBuf}, sync::{Arc, Mutex}};

/// what does not change within a stage: material, tag bits and drawn size of each recorded particle
pub struct Static { pub n: usize, pub mat: Vec<u8>, pub tag: Vec<u8>, pub size: Vec<u8>, pub rest: Vec<[u16; 3]> }
pub struct Picture { pub stage: usize, pub points: Vec<u8>, pub xray: Vec<u16> }
type Cache = Arc<Mutex<(BTreeMap<usize, Arc<Picture>>, HashSet<usize>)>>;
pub struct Player { pub id: String, dir: PathBuf, pub meta: Meta, pub stat: Vec<Arc<Static>>, cache: Cache, pub at: usize, pub playing: bool, clock: f64, head: f64 }

fn gunzip(p: &Path) -> Result<Vec<u8>> { let mut v = vec![]; flate2::read::GzDecoder::new(std::fs::File::open(p)?).read_to_end(&mut v)?; Ok(v) }
fn load_static(dir: &Path, m: &Meta, k: usize) -> Result<Static> {
    if m.version >= 3 { let b = zstd::stream::decode_all(std::fs::File::open(dir.join(format!("static{k}.bin")))?)?; let n = b.len() / 9; Ok(Static { n, mat: b[..n].into(), tag: b[n..2 * n].into(), size: b[2 * n..3 * n].into(), rest: b[3 * n..].chunks_exact(6).map(|c| [0, 1, 2].map(|i| u16::from_le_bytes([c[2 * i], c[2 * i + 1]]))).collect() }) }
    else { let b = std::fs::read(dir.join("static.bin"))?; let n = m.n; if b.len() < 2 * n { bail!("damaged recording") } let old = m.version == 0; Ok(Static { n, mat: b[..n].into(), tag: b[n..2 * n].iter().map(|&t| if old { [65, 64, 1, 128][t as usize & 3] } else { t }).collect(), size: if old || b.len() < 3 * n { vec![16; n] } else { b[2 * n..3 * n].into() }, rest: vec![] }) }
}
fn load(dir: &Path, m: &Meta, stat: &[Arc<Static>], i: usize) -> Result<Picture> {
    let stage = m.frames[i].stage; let s = stat.get(stage).context("stage")?; if m.version < 3 { return Ok(Picture { stage, points: gunzip(&dir.join(format!("p{i}.gz")))?, xray: gunzip(&dir.join(format!("x{i}.gz")))?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect() }) }
    let x = zstd::stream::decode_all(std::fs::File::open(dir.join(format!("x{i}.zst")))?)?; Ok(Picture { stage, points: decode(&std::fs::read(dir.join(format!("p{i}.zst")))?, &s.rest)?, xray: x.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect() })
}
pub fn read_meta(dir: &Path) -> Result<Meta> { let mut m: Meta = serde_json::from_slice(&std::fs::read(dir.join("meta.json"))?)?; if m.version == 0 { m.symx = m.half.is_none(); m.symy = true; m.half = Some(vec![m.panel / 2.0; 2]); m.shots = vec![crate::record::ShotMeta { dia: m.bullet_d, ..Default::default() }]; m.sheet = crate::model::Sheet { w: m.panel, h: Some(m.panel), ..Default::default() } } Ok(m) }
impl Player {
    pub fn open(dir: &Path, id: &str) -> Result<Player> { let meta = read_meta(dir)?; if meta.frames.is_empty() { bail!("no frames yet") } let mut p = Player { id: id.into(), dir: dir.into(), at: 0, playing: meta.status == "done", meta, stat: vec![], cache: Default::default(), clock: 0.0, head: 0.0 }; p.statics()?; Ok(p) }
    fn statics(&mut self) -> Result<()> { let n = self.meta.frames.iter().map(|f| f.stage).max().unwrap_or(0); while self.stat.len() <= n { self.stat.push(Arc::new(load_static(&self.dir, &self.meta, self.stat.len())?)) } Ok(()) }
    /// names what is on screen for the painter, which keeps pictures: a run that starts over uses the same frame numbers again
    pub fn key(&self) -> String { format!("{}/{}", self.id, self.meta.tries) }
    /// Picks up new frames while a run is still being calculated. False if the run has started over: then nothing of this recording is valid any more.
    pub fn refresh(&mut self) -> bool { if self.meta.status == "done" { return true } if let Ok(m) = read_meta(&self.dir) { if m.tries != self.meta.tries { return false } let end = self.at + 1 >= self.meta.frames.len(); if m.frames.len() >= self.meta.frames.len() { self.meta = m; let _ = self.statics(); if end && !self.playing { self.at = self.meta.frames.len() - 1 } } } true }
    pub fn seek(&mut self, i: usize) { self.at = i.min(self.meta.frames.len() - 1); self.head = self.meta.frames[self.at].t }
    /// the frame if it is loaded; otherwise it starts loading, with the next few
    pub fn picture(&self, ctx: &egui::Context) -> Option<Arc<Picture>> {
        let mut c = self.cache.lock().unwrap(); let n = self.meta.frames.len();
        let ahead = if self.playing { 14 } else { 5 }; for i in (self.at..(self.at + ahead).min(n)).chain(if self.playing && self.at + ahead >= n { 0..6.min(n) } else { 0..0 }) {
            if c.0.contains_key(&i) || !c.1.insert(i) { continue } let (cache, dir, meta, stat, ctx) = (self.cache.clone(), self.dir.clone(), Meta { frames: self.meta.frames.clone(), version: self.meta.version, ..Default::default() }, self.stat.clone(), ctx.clone());
            rayon::spawn(move || { let r = load(&dir, &meta, &stat, i); let mut c = cache.lock().unwrap(); c.1.remove(&i); if let Ok(p) = r { c.0.insert(i, Arc::new(p)); } drop(c); ctx.request_repaint() });
        }
        let bytes: usize = c.0.values().map(|p| p.points.len()).sum(); if bytes > 1_500_000_000 { let at = self.at; let far = c.0.keys().copied().max_by_key(|&k| if k < at { k + n - at } else { k - at }); if let Some(k) = far { c.0.remove(&k); } }
        c.0.get(&self.at).cloned()
    }
    /// one frame, straight from disk
    pub fn frame(dir: &Path, m: &Meta, stat: &[Arc<Static>], i: usize) -> Result<Picture> { load(dir, m, stat, i) }
    pub fn folder(&self) -> &Path { &self.dir }
    pub fn load_speed(&self) -> f64 { use rayon::prelude::*; let n = self.meta.frames.len().min(60); let t = std::time::Instant::now(); (0..n).into_par_iter().for_each(|i| { let _ = load(&self.dir, &self.meta, &self.stat, i); }); n as f64 / t.elapsed().as_secs_f64() }
    /// loads the first, middle and last frame
    pub fn test(&self) -> Result<()> { let n = self.meta.frames.len(); for i in [0, n / 2, n - 1] { let q = load(&self.dir, &self.meta, &self.stat, i)?; let x = &self.meta.xray; if q.points.len() != 12 * self.stat[q.stage].n || q.xray.len() != x.w * x.h * x.nm { bail!("frame {i} has the wrong size") } } Ok(()) }
    fn has(&self, i: usize) -> bool { self.cache.lock().unwrap().0.contains_key(&i) }
    /// `speed` is simulated microseconds per second; waits for frames that are not loaded yet
    pub fn tick(&mut self, now: f64, speed: f64) {
        let f = &self.meta.frames; let n = f.len(); if !self.playing { self.clock = now; self.head = f[self.at].t; return }
        if self.at + 1 >= n { if now - self.clock > 0.9 && self.meta.status != "running" { self.at = 0; self.head = f[0].t; self.clock = now } return }
        let want = self.head + (now - self.clock).clamp(0.0, 0.1) * speed; self.clock = now; let i = f.partition_point(|q| q.t <= want).max(1) - 1; if i <= self.at { self.head = want; return }
        match (self.at + 1..=i).rev().find(|&j| self.has(j)) { Some(j) => { self.head = if j == i { want } else { self.meta.frames[j].t }; self.at = j } None => self.head = self.meta.frames[self.at + 1].t }
    }
}
