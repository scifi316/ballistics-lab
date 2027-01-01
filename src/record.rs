//! Runs one simulation: fires the shots, follows bullet and bulge, decides the outcome and writes the recording.
use crate::{log::{say, Level}, gpu::{col, Event, Pack, Pinned}, model::*, sim::*, state::{self, Notes, State}};
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::{path::{Path, PathBuf}, sync::{atomic::{AtomicBool, Ordering::SeqCst}, mpsc, Arc, Mutex}, time::Instant};

#[derive(Clone, Debug, Default, Serialize, Deserialize)] #[serde(default)]
pub struct ShotNow { pub v: f64, pub bulge: f64 }
#[derive(Clone, Debug, Default, Serialize, Deserialize)] #[serde(default)]
pub struct Frame { pub t: f64, pub v: f64, pub vz: f64, pub vpanel: f64, pub bulge: f64, pub torn: f64, pub tip: f64, pub lost: f64, pub dia: f64, pub travel: f64, pub shot: usize, pub ke: f64, pub kea: f64, pub wb: f64, pub wa: f64, pub stage: usize, pub shots: Vec<ShotNow>, /// the head: how far its skin is pushed in, mm
    pub dent: f64, /// broken skin, mm²
    pub hole: f64, /// how deep the bullet is in it, mm
    pub deep: f64, /// energy taken up by it, J
    pub eh: f64 }
#[derive(Clone, Debug, Default, Serialize, Deserialize)] #[serde(default)]
pub struct ShotResult { pub verdict: String, pub vr: f64, pub bulge: f64, pub bulge_before: f64, pub bulge_t: f64, pub torn: f64, pub timeout: bool, pub over: bool, pub e0: f64, pub v0: f64, pub dia: f64, pub lost: f64, pub depth: f64, pub x: f64, pub y: f64, pub angle: f64, pub bullet: String, pub t0: Option<f64>, /// speed of the bullet when the outcome was decided
    pub vend: f64, /// and the time of that
    pub end: f64 }
#[derive(Clone, Debug, Default, Serialize, Deserialize)] #[serde(default)]
pub struct Energy { pub bullet_ke: f64, pub armor_ke: f64, pub bullet_work: f64, pub armor_work: f64, pub head: f64, pub other: f64 }
/// what reached the head
#[derive(Clone, Debug, Default, Serialize, Deserialize)] #[serde(default)]
pub struct HeadResult { pub touched: bool, pub dent: f64, pub broken: bool, /// deepest point of the bullet below the skin, mm
    pub depth: f64, pub through: bool, pub energy: f64 }
#[derive(Clone, Debug, Default, Serialize, Deserialize)] #[serde(default)]
pub struct HeadMeta { pub z: f64, pub depth: f64, pub skin: f64 }
#[derive(Clone, Debug, Default, Serialize, Deserialize)] #[serde(default)]
pub struct Outcome { #[serde(flatten)] pub worst: ShotResult, pub travel: f64, pub kept: f64, pub shots: Vec<ShotResult>, pub energy: Energy, #[serde(skip_serializing_if = "Option::is_none")] pub head: Option<HeadResult> }
#[derive(Clone, Debug, Default, Serialize, Deserialize)] #[serde(default)]
pub struct ShotMeta { pub x: f64, pub y: f64, pub angle: f64, pub dir: f64, pub v: f64, pub d: Vec<f64>, #[serde(rename = "D")] pub dia: f64 }
#[derive(Clone, Debug, Default, Serialize, Deserialize)] #[serde(default)]
pub struct LayerMeta { pub z0: f64, pub z1: f64, pub mat: String }
#[derive(Clone, Debug, Default, Serialize, Deserialize)] #[serde(default)]
pub struct Xray { pub w: usize, pub h: usize, pub nm: usize, pub px: f64, pub x0: f64 }
#[derive(Clone, Debug, Default, Serialize, Deserialize)] #[serde(default)]
pub struct Meta {
    pub version: u32, pub status: String, pub n: usize, pub ext: Vec<f64>, pub xs: f64, pub ys: f64, pub symx: bool, pub symy: bool, pub front: f64, pub back: f64, pub h: f64, pub materials: Vec<Material>, pub layers: Vec<LayerMeta>,
    #[serde(rename = "bulletLength")] pub bullet_length: f64, #[serde(rename = "bulletD")] pub bullet_d: f64, pub sheet: Sheet, #[serde(deserialize_with = "half")] pub half: Option<Vec<f64>>, pub shots: Vec<ShotMeta>, pub xray: Xray, pub particles: usize, pub cells: usize, pub dt: f64, pub frames: Vec<Frame>, pub panel: f64,
    pub standoff: f64, pub areal: f64, pub weight: f64, pub wall: f64, pub progress: f64, pub v0: f64, pub result: Option<Outcome>, /// recorded particles in each stage
    pub stages: Vec<usize>, /// most memory this process held, and memory of its data on the card, bytes
    pub ram: u64, pub vram: u64, /// how often the run was started over, and what the solver saw last
    pub tries: u32, pub health: Health, #[serde(skip_serializing_if = "Option::is_none")] pub head: Option<HeadMeta>,
}

/// The first version stored true here when only half the scene was mirrored, false for a quarter.
fn half<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Vec<f64>>, D::Error> { Ok(match serde_json::Value::deserialize(d)? { serde_json::Value::Bool(true) => Some(vec![]), serde_json::Value::Array(a) => Some(a.iter().filter_map(|v| v.as_f64()).collect()), _ => None }) }

fn quantile(v: &mut [f64], q: f64) -> f64 { v.sort_by(f64::total_cmp); let p = q * (v.len() - 1) as f64; let i = p as usize; let a = v[i]; let b = v[(i + 1).min(v.len() - 1)]; a + (b - a) * (p - i as f64) }

/// One particle plane of a layer, such as the back face of the armour: rest position, neighbours and area of each column.
struct Back { ids: Vec<i32>, x0: Vec<[f64; 2]>, z0: f32, area: Vec<f64>, links: Vec<(u32, u32, f64)>, edge: Vec<bool>, pos: Vec<[f64; 2]> }
impl Back {
    fn new(s: &Sim) -> Back { let b = &s.slabs[s.na - 1]; Back::plane(s, b, b.nz - 1) }
    fn plane(s: &Sim, b: &Slab, k: usize) -> Back {
        let l = &s.lat; let mut at = vec![u32::MAX; l.len()]; let mut o = Back { ids: vec![], x0: vec![], z0: b.zs[k].0 as f32, area: vec![], links: vec![], edge: vec![], pos: vec![] }; let lim = 0.15 * s.s.half.0.min(s.s.half.1);
        for &(i, j) in &b.cols { let (i, j) = (i as usize, j as usize); at[l.at(i, j)] = o.ids.len() as u32; o.ids.push(b.lat[l.at(i, j)] + k as i32); o.pos.push([l.gx[i], l.gy[j]]); o.x0.push([l.gx[i] + s.s.ox, l.gy[j] + s.s.oy]); o.area.push(l.wx[i] * l.wy[j]); o.edge.push(s.s.sheet.sdf(l.gx[i], l.gy[j]) > -lim) }
        for &(i, j) in &b.cols { let (i, j) = (i as usize, j as usize); let k = l.at(i, j); for (a, c) in [(i + 1, j), (i, j + 1)] { if a < l.gx.len() && c < l.gy.len() { let q = l.at(a, c); if at[q] != u32::MAX && b.tid[q] == b.tid[k] { o.links.push((at[k], at[q], (l.gx[a] - l.gx[i]).hypot(l.gy[c] - l.gy[j]).max(1e-6))) } } } }
        o
    }
}

type Word = &'static str;
mod word { // outcomes are kept as text in a saved state
    use super::{Word, RANK}; use serde::{Deserialize, Deserializer, Serialize, Serializer};
    pub fn serialize<S: Serializer>(v: &Option<Word>, s: S) -> Result<S::Ok, S::Error> { v.serialize(s) }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Word>, D::Error> { Ok(Option::<String>::deserialize(d)?.and_then(|o| RANK.iter().copied().find(|r| *r == o))) }
}
/// Follows one shot: bullet state, bulge and tearing around its own exit point, and the outcome.
#[derive(Serialize, Deserialize)]
pub struct Track { k: usize, d: f64, ex: [f64; 2], reach: f64, #[serde(skip)] near: Vec<bool>, #[serde(skip)] zone: Vec<bool>, #[serde(skip)] ring: Vec<bool>, peak: f64, peak_t: f64, torn0: f64, bulge0: f64, depth: f64, e0: f64, t0: Option<f64>, last: Frame, #[serde(with = "word")] verdict: Option<Word>, over: bool, timeout: bool, vend: f64, end: f64, fin: (f64, f64, f64, f64) }
struct Now<'a> { t: f64, x: &'a [[f64; 3]], v: &'a [[f64; 3]], alive: &'a [bool], raw: &'a [f64], ok: &'a [bool], torn: &'a [bool], bvz: &'a [f64] }
impl Track {
    fn new(s: &Setup, k: usize) -> Track {
        let q = &s.shots[k]; let ex = [q.x + q.d[0] / q.d[2] * s.thick, q.y + q.d[1] / q.d[2] * s.thick]; let mut reach = 40f64; for (j, o) in s.shots.iter().enumerate() { if j != k { reach = reach.min(((o.x - q.x).hypot(o.y - q.y) / 2.0).max(1.2 * q.b.d)) } }
        Track { k, d: q.b.d, ex, reach, near: vec![], zone: vec![], ring: vec![], peak: 0.0, peak_t: 0.0, torn0: 0.0, bulge0: 0.0, depth: 0.0, e0: 0.5 * q.mass.iter().sum::<f64>() * q.v * q.v * s.sym(), t0: None, last: Frame::default(), verdict: None, over: false, timeout: false, vend: 0.0, end: 0.0, fin: (0.0, 0.0, 0.0, 0.0) }
    }
    fn masks(&mut self, b: &Back, lim: f64) {
        let r: Vec<f64> = b.pos.iter().map(|p| (p[0] - self.ex[0]).hypot(p[1] - self.ex[1])).collect(); self.near = r.iter().map(|&r| r < 2.5 * self.d).collect(); self.zone = r.iter().map(|&r| r < self.reach).collect(); self.ring = r.iter().map(|&r| r > 0.35 * lim && r < 0.7 * lim).collect(); if !self.ring.contains(&true) { self.ring = vec![true; r.len()] }
    }
    fn look(&mut self, s: &Setup, b: &Back, n: Now, tmax: f64, behind: f64) {
        let q = &s.shots[self.k]; let f = [if s.symx { 0.0 } else { 1.0 }, if s.symy { 0.0 } else { 1.0 }, 1.0]; let w: Vec<f64> = q.mass.iter().zip(n.alive).map(|(m, a)| if *a { *m } else { 0.0 }).collect(); let ws = w.iter().sum::<f64>().max(1e-9);
        let vm = [0, 1, 2].map(|i| w.iter().zip(n.v).map(|(w, v)| w * v[i]).sum::<f64>() / ws * f[i]); let (vz, sp) = (vm[2], (vm[0] * vm[0] + vm[1] * vm[1] + vm[2] * vm[2]).sqrt());
        let mut o: Vec<usize> = (0..w.len()).collect(); o.sort_by(|&a, &b| n.x[a][2].total_cmp(&n.x[b][2])); let mut acc = 0.0; let half_mass = o.iter().find(|&&i| { acc += w[i]; acc >= 0.5 * ws }).map_or(0.0, |&i| n.x[i][2]);
        let mut flat: Vec<f64> = n.raw.iter().zip(n.ok).zip(&self.zone).filter(|x| *x.0 .1 && *x.1).map(|x| *x.0 .0).collect(); let bulge = if flat.len() > 4 { let k = flat.len() - 4; *flat.select_nth_unstable_by(k, f64::total_cmp).1 } else { 0.0 }.max(0.0);
        let (rs, rn) = n.bvz.iter().zip(&self.ring).filter(|x| *x.1).fold((0.0, 0), |a, x| (a.0 + x.0, a.1 + 1)); let vr = rs / rn.max(1) as f64;
        let ntorn: f64 = (0..b.area.len()).filter(|&i| n.torn[i] && self.near[i]).map(|i| b.area[i]).sum::<f64>() * s.sym(); let new = ntorn - self.torn0; let live = |g: &dyn Fn(&[f64; 3]) -> f64| -> Vec<f64> { n.x.iter().zip(n.alive).filter(|x| *x.1).map(|x| g(x.0)).collect() };
        let mut zs = live(&|p| p[2]); let tip = if zs.is_empty() { s.ext[2] } else { quantile(&mut zs, 0.98) }; let lost = 1.0 - ws / q.mass.iter().sum::<f64>(); let mut holed = new > 0.2 * std::f64::consts::PI * self.d * self.d / 4.0;
        if self.t0.is_none() { self.t0 = Some(n.t); self.peak = bulge; self.bulge0 = bulge; self.peak_t = n.t; self.torn0 = ntorn; holed = false }
        let new = ntorn - self.torn0; let el = n.t - self.t0.unwrap(); self.depth = self.depth.max(tip - s.front); let shut = self.over || self.verdict == Some("perforated"); if !shut && bulge > self.peak + 0.05 { self.peak = bulge; self.peak_t = n.t }
        let c = [0, 1].map(|i| if [s.symx, s.symy][i] { [s.ox, s.oy][i] } else { w.iter().zip(n.x).map(|(w, x)| w * x[i]).sum::<f64>() / ws }); let mut rs = live(&|p| (p[0] - c[0]).hypot(p[1] - c[1])); let dia = if rs.is_empty() { 0.0 } else { 2.0 * quantile(&mut rs, 0.97) };
        let prev = std::mem::take(&mut self.last); self.last = Frame { v: sp * 1e3, vz: vz * 1e3, bulge, torn: new.max(0.0), tip: tip - s.front, lost, vpanel: vr * 1e3, dia, ..Default::default() };
        if lost > 0.5 && self.verdict.is_some() { let k = &prev; self.last.v = k.v; self.last.vz = k.vz; self.last.tip = k.tip; self.last.dia = k.dia } // most of the bullet has left the picture: keep its last values
        if shut { return }
        let (v0, rel) = (q.v, vz - vr);
        let mut z = if holed && rel > 0.012 && (half_mass.min(tip - 15.0) > s.back + (self.peak * 0.3).max(3.0) + 15.0 || lost > 0.3) { Some("perforated") }
            else if !holed && bulge > behind - 4.0 { self.over = true; Some("stopped") } // the bulge fills the space behind
            else if lost > 0.5 { Some(if holed { "perforated" } else { "deflected" }) }
            else if vz < -0.02 * v0 && bulge < self.peak - 0.2 && n.t - self.peak_t > 20.0 { Some("stopped") }
            else if n.t - self.peak_t > 60.0 && rel.abs() < 0.03 * v0 { Some("stopped") }
            else if q.ang > 0.3 && vz < 0.15 * sp && sp > 0.3 * v0 && el > 80.0 { Some("deflected") }
            else if el >= tmax - 1e-6 { self.timeout = n.t - self.peak_t < 20.0; Some(if holed && tip > s.back && rel > 0.02 { "perforated" } else { "stopped" }) } else { None };
        if z == Some("stopped") && holed { z = Some("cracked") }
        // a caught bullet can still tear or push through the back later on; nothing else changes an outcome
        if let Some(o) = self.verdict { if !(o == "stopped" && matches!(z, Some("cracked") | Some("perforated")) || o == "cracked" && z == Some("perforated")) { return } }
        if z.is_some() { self.verdict = z; self.vend = sp * 1e3; self.end = n.t; self.fin = (if z == Some("perforated") { vz * 1e3 } else { 0.0 }, new.max(0.0), dia, lost) }
    }
    fn result(&self, s: &Setup) -> ShotResult {
        let q = &s.shots[self.k]; let done = self.verdict.is_some(); let l = &self.last;
        ShotResult { verdict: self.verdict.unwrap_or(if self.t0.is_some() { "cancelled" } else { "not fired" }).into(), vr: self.fin.0, bulge: self.peak, bulge_before: self.bulge0, bulge_t: self.peak_t - self.t0.unwrap_or(0.0), torn: if done { self.fin.1 } else { l.torn }, timeout: self.timeout, over: self.over, e0: self.e0,
            v0: q.v * 1e3, dia: if done { self.fin.2 } else { l.dia }, lost: if done { self.fin.3 } else { l.lost }, depth: self.depth, x: q.x, y: q.y, angle: q.ang.to_degrees(), bullet: q.b.name.clone(), t0: self.t0, vend: self.vend, end: self.end }
    }
}

// tag bits of recorded particles: 1,2,4 = on the x-z plane through shot 1,2,3; 8,16,32 = on the y-z plane; 64 bullet; 128 outer face or edge; none = inside
struct Picked { ids: Vec<i32>, tag: Vec<u8>, size: Vec<u8>, mat: Vec<u8>, rest: Vec<[u16; 3]> }
fn pick(s: &Sim, solid: f64) -> Picked {
    let (st, l) = (&s.s, &s.lat); let mut o = Picked { ids: vec![], tag: vec![], size: vec![], mat: vec![], rest: vec![] }; let q16 = |p: [f64; 3]| [0, 1, 2].map(|i| ((p[i] / st.ext[i]).clamp(0.0, 1.0) * 65534.0) as u16);
    for (k, q) in st.shots.iter().enumerate() { for i in 0..q.n { let mut t = 64u8; if (q.off[i][1] as f64).abs() < st.h * 1.01 { t |= 1 << k } if (q.off[i][0] as f64).abs() < st.h * 1.01 { t |= 8 << k } o.ids.push((q.start + i) as i32); o.tag.push(t); o.size.push(16); o.mat.push(0); o.rest.push(q16([st.ox + q.x, st.oy + q.y, st.front])) } }
    let line = |g: &[f64], w: &[f64], v: f64| (0..g.len()).filter(|&i| v - g[i] >= -w[i] / 2.0 && v - g[i] < w[i] / 2.0).min_by(|&a, &b| (g[a] - v).abs().total_cmp(&(g[b] - v).abs())).unwrap_or(if v > 0.0 { g.len() - 1 } else { 0 });
    let cut: Vec<(usize, usize)> = st.shots.iter().map(|q| (line(&l.gx, &l.wx, q.x + 1e-6), line(&l.gy, &l.wy, q.y + 1e-6))).collect(); let ncol: usize = s.slabs.iter().map(|b| b.cols.len()).sum();
    // solid material around the impacts, thinned evenly if there is too much of it; armour and head each have their own share
    let near = |b: &Slab, i: usize, j: usize| st.shots.iter().enumerate().any(|(k, q)| { let t = ((b.z0 + b.z1) / 2.0 - st.front) / q.d[2]; st.stage_of[k] <= s.stage && (l.gx[i] - q.x - t * q.d[0]).hypot(l.gy[j] - q.y - t * q.d[1]) < (1.6 * q.b.d + 4.0).max(16.0) });
    let thins = [&s.slabs[..s.na], &s.slabs[s.na..]].map(|v| { let count: usize = v.iter().map(|b| b.cols.iter().filter(|c| near(b, c.0 as usize, c.1 as usize)).count() * b.nz).sum(); (count as f64 / (solid * 1e6).max(1.0)).ceil().max(1.0) as usize }); let fst = ((2.0 * ncol as f64 / 160e3).sqrt().ceil() as usize).max(1);
    for (at, b) in s.slabs.iter().enumerate() {
        let thin = thins[(at >= s.na) as usize]; let has = |i: isize, j: isize| if i < 0 || j < 0 || i as usize >= l.gx.len() || j as usize >= l.gy.len() { i32::MIN } else { let k = l.at(i as usize, j as usize); if b.lat[k] < 0 { i32::MIN } else { b.tid[k] } };
        for &(i, j) in &b.cols {
            let (i, j) = (i as usize, j as usize); let k0 = b.lat[l.at(i, j)]; let me = b.tid[l.at(i, j)]; let mut t = 0u8; for (k, c) in cut.iter().enumerate() { if j == c.1 { t |= 1 << k } if i == c.0 { t |= 8 << k } }
            let (x, y) = (i as isize, j as isize); let rim = (has(x - 1, y) != me && !(st.symx && i == 0)) || has(x + 1, y) != me || (has(x, y - 1) != me && !(st.symy && j == 0)) || has(x, y + 1) != me; let nr = solid > 0.0 && near(b, i, j); let w = l.wx[i].max(l.wy[j]) / st.h * 16.0; let deep = |k: usize| if at >= s.na { b.zs[k].1 / st.h * 16.0 } else { 0.0 };
            for k in 0..b.nz {
                let face = (k == 0 || k == b.nz - 1) && (nr || (i % fst == 0 && j % fst == 0)); let inner = nr && (i + 2 * j + 3 * k) % thin == 0; if t == 0 && !face && !rim && !inner { continue }
                let f = if t != 0 { 1.0 } else if face && !nr { fst as f64 } else if inner && !face && !rim { (thin as f64).cbrt() * 1.1 } else { 1.0 };
                o.ids.push(k0 + k as i32); o.tag.push(t | if face || rim { 128 } else { 0 }); o.size.push((w.max(deep(k)) * f).clamp(16.0, 255.0) as u8); o.mat.push(b.m as u8); o.rest.push(q16([l.gx[i] + st.ox, l.gy[j] + st.oy, b.zs[k].0]));
            }
        }
    }
    o
}

/// Frame on disk: byte planes of the difference to the rest position, then six value planes; small after compression.
pub fn encode(rec: &[u16], rest: &[[u16; 3]]) -> Vec<u8> {
    let n = rest.len(); let b: &[u8] = bytemuck::cast_slice(rec); let mut o = vec![0u8; 12 * n];
    for i in 0..n { let dead = rec[6 * i] == 65535; for c in 0..3 { let v = if dead { 32768 } else { rec[6 * i + c].wrapping_sub(rest[i][c]) }; o[2 * c * n + i] = v as u8; o[(2 * c + 1) * n + i] = (v >> 8) as u8 } for c in 0..6 { o[(6 + c) * n + i] = b[12 * i + 6 + c] } }
    zstd::bulk::compress(&o, 1).unwrap()
}
pub fn decode(z: &[u8], rest: &[[u16; 3]]) -> Result<Vec<u8>> {
    let n = rest.len(); let a = zstd::bulk::decompress(z, 12 * n)?; if a.len() != 12 * n { bail!("damaged frame") } let mut o = vec![0u8; 12 * n];
    let p: Vec<&[u8]> = (0..12).map(|c| &a[c * n..(c + 1) * n]).collect();
    for (i, r) in o.chunks_exact_mut(12).enumerate() { let v = [p[0][i] as u16 | (p[1][i] as u16) << 8, p[2][i] as u16 | (p[3][i] as u16) << 8, p[4][i] as u16 | (p[5][i] as u16) << 8]; let dead = v == [32768; 3]; for c in 0..3 { let w = if dead { 65535 } else { v[c].wrapping_add(rest[i][c]) }.to_le_bytes(); r[2 * c] = w[0]; r[2 * c + 1] = w[1] } for c in 6..12 { r[c] = p[c][i] } }
    Ok(o)
}

struct Job { fr: usize, ev: Event, p: Pinned, x: Pinned, rest: Arc<Vec<[u16; 3]>>, }
/// Compresses and writes frames on other threads while the card computes the next ones.
struct Writer { tx: Option<mpsc::Sender<Job>>, back: mpsc::Receiver<(Pinned, Pinned)>, hands: Vec<std::thread::JoinHandle<()>>, done: Arc<Mutex<Vec<bool>>>, out: usize, failed: Arc<AtomicBool> }
impl Writer {
    /// `have`: frames that are there already
    fn new(dir: PathBuf, have: usize) -> Writer {
        let (tx, rx) = mpsc::channel::<Job>(); let rx = Arc::new(Mutex::new(rx)); let (btx, back) = mpsc::channel(); let done = Arc::new(Mutex::new(vec![true; have])); let failed = Arc::new(AtomicBool::new(false));
        let hands = (0..5).map(|_| { let (rx, btx, done, dir, failed) = (rx.clone(), btx.clone(), done.clone(), dir.clone(), failed.clone()); std::thread::spawn(move || loop {
            let Ok(j) = rx.lock().unwrap().recv() else { return }; let ok = j.ev.wait().is_ok() && std::fs::write(dir.join(format!("p{}.zst", j.fr)), encode(&j.p.slice()[..j.rest.len() * 6], &j.rest)).is_ok() && std::fs::write(dir.join(format!("x{}.zst", j.fr)), zstd::bulk::compress(bytemuck::cast_slice(j.x.slice()), 1).unwrap()).is_ok();
            if ok { done.lock().unwrap()[j.fr] = true } else { failed.store(true, SeqCst) } let _ = btx.send((j.p, j.x));
        }) }).collect(); Writer { tx: Some(tx), back, hands, done, out: 0, failed }
    }
    fn buffers(&mut self, n: usize, m: usize) -> Result<(Pinned, Pinned)> { if self.out < 8 { self.out += 1; return Ok((Pinned::new(n)?, Pinned::new(m)?)) } let b = self.back.recv()?; if b.0.n < n { return Ok((Pinned::new(n)?, b.1)) } Ok(b) }
    fn send(&mut self, j: Job) -> Result<()> { if self.failed.load(SeqCst) { bail!("Could not write the recording; is the disk full?") } self.done.lock().unwrap().push(false); self.tx.as_ref().unwrap().send(j).map_err(|_| anyhow::anyhow!("The recording threads stopped"))?; Ok(()) }
    fn ready(&self) -> usize { self.done.lock().unwrap().iter().take_while(|d| **d).count() }
    fn finish(&mut self) -> Result<()> { self.tx = None; for h in self.hands.drain(..) { let _ = h.join(); } if self.failed.load(SeqCst) { bail!("Could not write the recording; is the disk full?") } Ok(()) }
}

const RANK: [&str; 6] = ["perforated", "cracked", "stopped", "deflected", "cancelled", "not fired"];
pub type Probe<'a> = &'a mut dyn FnMut(&Sim, &Frame);
/// what the window wants from a run
#[derive(Clone, Copy, PartialEq)] pub enum Ask { Go, Stop, Pause }

pub fn simulate(cfg: &Config, lib: &Library, out: Option<&Path>, stop: &dyn Fn() -> Ask, mut probe: Option<Probe>, from: Option<State>) -> Result<Meta> {
    let clock = Instant::now(); let cfg = &Config { cfl: from.as_ref().map_or(cfg.cfl, |f| f.notes.cfl), ..cfg.clone() }; let setup = Setup::new(cfg, lib)?; let cfg = setup.cfg.clone(); let mut sim = Sim::new(setup)?; if from.as_ref().is_some_and(|f| f.notes.rate.is_empty()) { sim.single()? } let often = (cfg.impact.round() as usize).clamp(1, 8); let nsub = (cfg.interval / sim.dt / (often * sim.unit()) as f64).ceil().max(1.0) as usize * often * sim.unit(); let mut close = 0.0; let hurt = 0.1 * std::f64::consts::PI / 4.0 * sim.s.shots.iter().map(|q| q.b.d).fold(f64::MAX, f64::min).powi(2); sim.set_dt(cfg.interval / nsub as f64)?;
    let (old, mut resumed) = match from { None => (None, false), Some(f) => { let n = f.notes; if (n.dt / sim.dt - 1.0).abs() > 1e-9 || !n.rate.is_empty() && n.rate != sim.rate || n.tracks.len() != sim.s.shots.len() { bail!("The saved state does not fit these settings") } sim.restore(n.stage, n.t, n.steps, f.cols, f.glue, n.whole)?; (Some(Notes { tracks: n.tracks, meta: n.meta, ..n }), true) } };
    let ns = sim.s.shots.len(); let (nb, sym, lim) = (sim.nb, sim.s.sym(), sim.s.half.0.min(sim.s.half.1)); let mut back = Back::new(&sim); let mut tracks: Vec<Track> = (0..ns).map(|k| Track::new(&sim.s, k)).collect(); let mut skin = skin_of(&sim);
    // x-ray window: the impacts plus some panel
    let s = &sim.s; let xs = |f: fn(f64, f64) -> f64, a: f64| s.shots.iter().map(|q| q.x).fold(a, f); let (rx0, rx1) = ((xs(f64::min, f64::MAX) - 42.0).max(-s.half.0 - 4.0), (xs(f64::max, f64::MIN) + 42.0).min(s.half.0 + 4.0)); let px = (cfg.dx / 2.0).max(0.25).max((rx1 - rx0) / 420.0); let (iw, ih) = (((rx1 - rx0) / px) as usize, (s.ext[2] / px) as usize); let nm = s.mats.len(); let vtop = s.shots.iter().map(|q| q.v).fold(0.0, f64::max);
    let mut meta = Meta { version: 3, status: "running".into(), ext: s.ext.to_vec(), xs: s.ox, ys: s.oy, symx: s.symx, symy: s.symy, front: s.front, back: s.back, h: s.h, materials: s.order.iter().zip(&s.mats).map(|(k, m)| { let mut m = m.clone(); m.0.insert("id".into(), k.1.clone().into()); m.0.insert("role".into(), k.0.to_string().into()); m }).collect(),
        layers: sim.slabs.iter().map(|l| LayerMeta { z0: l.z0, z1: l.z1, mat: l.mat.clone() }).collect(), bullet_length: s.shots.iter().map(|q| q.l).fold(0.0, f64::max), bullet_d: s.shots[0].b.d, sheet: s.sheet.clone(), half: Some(vec![s.half.0, s.half.1]),
        shots: s.shots.iter().zip(&cfg.shots).map(|(q, c)| ShotMeta { x: q.x, y: q.y, angle: c.angle, dir: c.dir, v: q.v * 1e3, d: q.d.to_vec(), dia: q.b.d }).collect(), xray: Xray { w: iw, h: ih, nm, px, x0: rx0 }, dt: sim.dt, panel: 2.0 * s.half.0.max(s.half.1), standoff: cfg.standoff,
        areal: s.layers.iter().map(|l| l.t * s.mats[s.order.iter().position(|o| o.0 == 'a' && o.1 == l.mat).unwrap()].get("rho")).sum(), weight: sim.armour_mass * sym / 1000.0, v0: vtop * 1e3, head: s.head.zip(cfg.head.as_ref()).map(|(z, h)| HeadMeta { z: z.0, depth: h.depth, skin: h.skin }), ..Default::default() };
    let (mut fired, mut esum, mut before) = (0, 0.0, 0.0); if let Some(o) = old { fired = o.fired; esum = o.esum; close = o.close; before = o.meta.wall; meta = Meta { status: "running".into(), result: None, ..o.meta }; tracks = o.tracks; for t in &mut tracks { if t.timeout { t.timeout = false; t.verdict = None } } } for t in &mut tracks { t.masks(&back, lim) }
    meta.tries = cfg.tries; if fired > 0 { sim.health.given = esum }
    say(Level::Info, format!("{} {:.2} million particles, grid {} mm, time step {:.4} µs{}", if fired > 0 { "Going on with" } else { "Starting:" }, sim.n as f64 / 1e6, cfg.dx, sim.dt, if sim.unit() > 1 { format!(", the head takes {} at once", sim.unit()) } else { String::new() }));
    let wall = || ((before + clock.elapsed().as_secs_f64()) * 10.0).round() / 10.0;
    let mut writer = match out { Some(d) => { std::fs::create_dir_all(d)?; Some(Writer::new(d.into(), meta.frames.len())) } None => None }; let mut rest = Arc::new(vec![]);
    let prepare = |sim: &Sim, meta: &mut Meta, fresh: bool| -> Result<Arc<Vec<[u16; 3]>>> { // particles to record in this stage
        meta.particles = sim.n; let Some(d) = out else { return Ok(Arc::new(vec![])) }; let mut k = pick(sim, cfg.solid); let inf = sim.gpu.take(col::INFO, Some(&k.ids[..nb.min(k.ids.len())]), nb)?; for i in 0..nb { k.mat[i] = inf[i].to_bits() as u8 } sim.gpu.record(&k.ids, nm * iw * ih)?; if !fresh { return Ok(Arc::new(k.rest)) }
        let mut b = k.mat; b.extend(&k.tag); b.extend(&k.size); b.extend_from_slice(bytemuck::cast_slice(&k.rest)); std::fs::write(d.join(format!("static{}.bin", meta.stages.len())), zstd::bulk::compress(&b, 1)?)?; meta.n = meta.n.max(k.ids.len()); meta.stages.push(k.ids.len()); Ok(Arc::new(k.rest)) };
    if out.is_some() { rest = prepare(&sim, &mut meta, !resumed)? } else { meta.particles = sim.n }
    let save = |meta: &Meta, ready: usize| -> Result<()> { let Some(d) = out else { return Ok(()) }; let m = Meta { frames: meta.frames[..ready].to_vec(), ..meta.clone() }; write_meta(d, &m) };
    let mut nxt: Vec<Option<f64>> = sim.s.shots.iter().map(|q| q.delay).collect(); let auto: Vec<bool> = nxt.iter().map(Option::is_none).collect(); nxt[0] = nxt[0].or(Some(0.0)); let (mut cancelled, mut last_save) = (false, Instant::now()); let bullet_ids: Vec<i32> = (0..nb as i32).collect();
    // a bullet that is through the armour is followed until it has stopped in the head or left it
    let flying = |sim: &Sim, tracks: &[Track]| match &cfg.head { Some(h) if cfg.run.is_none() => tracks.iter().any(|t| t.verdict == Some("perforated") && t.last.vz > 15.0 && t.last.lost < 0.5 && t.last.tip < sim.s.thick + cfg.standoff + h.depth + 5.0 && sim.t - t.t0.unwrap() < cfg.tmax), _ => false };
    let keep = |sim: &Sim, meta: &Meta, tracks: &mut Vec<Track>, fired: usize, esum: f64, close: f64| -> Result<()> { let Some(d) = out.filter(|_| cfg.parent.is_none()) else { return Ok(()) }; let n = Notes { stage: sim.stage, t: sim.t, dt: sim.dt, steps: sim.steps, cfl: cfg.cfl, rate: sim.rate.clone(), whole: true, fired, esum, close, tracks: std::mem::take(tracks), meta: meta.clone() }; let r = state::save(d, &n, sim); *tracks = n.tracks; r };
    loop {
        if resumed { resumed = false; sim.step(if sim.t < close { nsub / often } else { nsub })? }
        // release whatever is due: a fixed delay, or "auto" = when the panel has come to rest after the shot before
        while fired < ns {
            if !auto[fired] || fired == 0 { if sim.t < nxt[fired].unwrap() - 1e-6 { break } }
            else {
                if tracks[..fired].iter().any(|t| t.verdict.is_none() || sim.t - t.t0.unwrap() < cfg.least - 1e-6) { break }
                sim.settle(24.0, sim.s.back + tracks[..fired].iter().map(|t| t.peak).fold(0.0, f64::max) + 3.0)?; let q = sim.s.stage_of[fired];
                if q != sim.stage { sim.refine(q)?; back = Back::new(&sim); skin = skin_of(&sim); for t in &mut tracks { t.masks(&back, lim) } if out.is_some() { rest = prepare(&sim, &mut meta, true)? } else { meta.particles = sim.n } }
            }
            sim.fire(fired)?; close = sim.t + 40.0 - 1e-6; esum += tracks[fired].e0; fired += 1; sim.health.given = esum; say(Level::Info, format!("Shot {fired} fired at {:.1} µs with {:.0} J", sim.t, tracks[fired - 1].e0));
        }
        let g = &sim.gpu; let three = |c: usize, ids: &[i32]| -> Result<Vec<[f64; 3]>> { let a: Vec<Vec<f32>> = (0..3).map(|i| g.take(c + i, Some(ids), ids.len())).collect::<Result<_>>()?; Ok((0..ids.len()).map(|i| [a[0][i] as f64, a[1][i] as f64, a[2][i] as f64]).collect()) };
        let (bx, bv, q) = (three(col::X, &bullet_ids)?, three(col::VX, &bullet_ids)?, three(col::X, &back.ids)?); let bvz: Vec<f64> = g.take(col::VX + 2, Some(&back.ids), back.ids.len())?.iter().map(|&v| v as f64).collect(); let idle = |ids: &[i32]| -> Result<Vec<bool>> { Ok(g.take(col::INFO, Some(ids), ids.len())?.iter().map(|f| f.to_bits() & (col::DEAD | col::WAIT) == 0).collect()) }; let (blive, ba) = (idle(&bullet_ids)?, idle(&back.ids)?);
        let mut torn = vec![false; q.len()]; for &(a, b, d) in &back.links { let (p, r) = (q[a as usize], q[b as usize]); if ((p[0] - r[0]).powi(2) + (p[1] - r[1]).powi(2) + (p[2] - r[2]).powi(2)).sqrt() / d > 3.5 { torn[a as usize] = true; torn[b as usize] = true } } // neighbours on the back face pulled far apart
        let ok: Vec<bool> = ba.iter().zip(&torn).map(|(a, t)| *a && !*t).collect(); let mut raw: Vec<f64> = q.iter().map(|p| p[2] - back.z0 as f64).collect(); let (es, en) = (0..raw.len()).filter(|&i| back.edge[i] && ba[i]).fold((0.0, 0), |a, i| (a.0 + raw[i], a.1 + 1)); let travel = if en > 0 { es / en as f64 } else { 0.0 }; if cfg.edge == "free" { raw.iter_mut().for_each(|r| *r -= travel) }
        for t in &mut tracks[..fired] { let e = &sim.s.shots[t.k]; let e = e.start..e.start + e.n; t.look(&sim.s, &back, Now { t: sim.t, x: &bx[e.clone()], v: &bv[e.clone()], alive: &blive[e], raw: &raw, ok: &ok, torn: &torn, bvz: &bvz }, cfg.run.filter(|_| t.k == ns - 1).unwrap_or(cfg.tmax), sim.s.deep) }
        let su = g.sums()?.map(|v| v * sym); let l = if fired > 0 { tracks[fired - 1].last.clone() } else { Frame { v: vtop * 1e3, ..Default::default() } };
        let rec = Frame { t: (sim.t * 1000.0).round() / 1000.0, travel, shot: fired, ke: su[0], kea: su[1], wb: su[3], wa: su[4], stage: sim.stage, shots: tracks[..fired].iter().map(|t| ShotNow { v: t.last.v, bulge: t.last.bulge }).collect(), ..l }; let mut rec = rec;
        if let Some(k) = &skin { // the inner face of the skin tells how far it is pushed in and where it is broken
            let p = three(col::X, &k.ids)?; let flag: Vec<u32> = g.take(col::INFO, Some(&k.ids), k.ids.len())?.iter().map(|f| f.to_bits()).collect(); let mut gone: Vec<bool> = flag.iter().map(|f| f & (col::DEAD | col::FAIL) != 0).collect();
            for &(a, b, d) in &k.links { let (p, r) = (p[a as usize], p[b as usize]); if ((p[0] - r[0]).powi(2) + (p[1] - r[1]).powi(2) + (p[2] - r[2]).powi(2)).sqrt() / d > 3.5 { gone[a as usize] = true; gone[b as usize] = true } }
            let mut z: Vec<f64> = p.iter().zip(&gone).filter(|x| !x.1).map(|x| x.0[2] - k.z0 as f64).collect(); z.sort_by(f64::total_cmp); rec.dent = z.iter().rev().nth(4).copied().unwrap_or(0.0).max(0.0); rec.hole = k.area.iter().zip(&gone).filter(|x| *x.1).map(|x| x.0).sum::<f64>() * sym;
            // broken when enough of it has torn, or when a bullet is well past the skin around it
            let deep = tracks[..fired].iter().map(|t| t.last.tip).fold(0.0, f64::max) - sim.s.thick - cfg.standoff; let most = z.last().copied().unwrap_or(0.0); if rec.hole > hurt || deep > cfg.head.as_ref().map_or(0.0, |h| h.skin) + most.max(0.0) + 4.0 || meta.frames.last().is_some_and(|f| f.deep > 0.0) { rec.deep = deep.max(0.0) } rec.eh = su[2] + su[5];
        }
        if ![rec.v, rec.ke, rec.kea, rec.eh].iter().all(|v| v.is_finite()) || rec.ke + rec.kea + rec.eh + rec.wa + rec.wb > 1.15 * esum.max(1e-9) { say(Level::Warning, format!("Energy is out of balance at {:.1} µs: {:.0} J, but the bullets brought {esum:.0} J", rec.t, rec.ke + rec.kea + rec.eh + rec.wa + rec.wb)); bail!(Unstable) } // energy can only be used up
        if let Some(w) = &mut writer { let (p, x) = w.buffers(rest.len() * 6, nm * iw * ih)?; let e = &sim.s.ext; let ev = g.frame(&Pack { ext: [e[0] as f32, e[1] as f32, e[2] as f32], vtop: vtop as f32 }, &p, nm, iw, ih, rx0, px, sim.s.symx, sim.s.ox, (1 + sim.s.symy as u8) as f64 / 40.0, &x)?; w.send(Job { fr: meta.frames.len(), ev, p, x, rest: rest.clone() })? }
        if let Some(p) = &mut probe { p(&sim, &rec) } if rec.dent > 0.05 && meta.frames.last().is_some_and(|f| f.dent <= 0.05) { say(Level::Info, format!("Something reached the head at {:.1} µs", rec.t)) } meta.frames.push(rec); meta.health = sim.health.clone(); meta.wall = wall(); meta.cells = sim.blocks * 64; meta.ram = crate::usage::peak(); meta.vram = crate::gpu::held();
        let done = tracks.iter().filter(|t| t.verdict.is_some()).count(); let cur = if fired > 0 { let q = &tracks[fired - 1]; let lim = match cfg.run { Some(r) if fired == ns => r, _ if q.verdict.is_none() => cfg.tmax, _ => cfg.least.max(1.0) }; ((sim.t - q.t0.unwrap()) / lim).min(1.0) } else { 0.0 }; meta.progress = ((fired.max(1) - 1) as f64 + cur) / ns as f64;
        match stop() {
            Ask::Stop => { cancelled = done < ns; break }
            Ask::Pause => { if let Some(w) = &mut writer { w.finish()? } meta.status = "paused".into(); keep(&sim, &meta, &mut tracks, fired, esum, close)?; save(&meta, meta.frames.len())?; return Ok(meta) }
            Ask::Go => {}
        }
        if done == ns && !(cfg.full && sim.t < cfg.tmax) && sim.t - tracks[ns - 1].t0.unwrap() >= cfg.run.unwrap_or(cfg.least) - 1e-6 && !flying(&sim, &tracks) { break }
        if let Some(w) = &writer { if last_save.elapsed().as_millis() > 150 { save(&meta, w.ready())?; last_save = Instant::now() } } sim.step(if sim.t < close { nsub / often } else { nsub })?;
    }
    // energy shares: at the end, or when the last bullet went through, before it leaves the picture
    let gone = tracks[ns - 1].verdict == Some("perforated"); let f = meta.frames.iter().find(|f| gone && f.t >= tracks[ns - 1].end - 1e-3).or(meta.frames.last()).unwrap().clone(); let r: Vec<ShotResult> = tracks.iter().map(|t| t.result(&sim.s)).collect(); let rank = |v: &str| RANK.iter().position(|q| *q == v).unwrap(); let mut worst = if cancelled { r[0].clone() } else { r.iter().min_by_key(|q| rank(&q.verdict)).unwrap().clone() }; let kept = 1.0 - worst.lost;
    let top = r.iter().max_by(|a, b| a.bulge.total_cmp(&b.bulge)).unwrap(); if cancelled { worst.verdict = "cancelled".into() } worst.vr = r.iter().map(|q| q.vr).fold(0.0, f64::max); worst.bulge = top.bulge; worst.bulge_t = top.bulge_t; worst.over = r.iter().any(|q| q.over); worst.vend = r.iter().filter(|q| q.over).map(|q| q.vend).fold(worst.vend, f64::max); worst.timeout = r.iter().any(|q| q.timeout); worst.e0 = esum;
    meta.result = Some(Outcome { worst, travel: f.travel, kept, shots: r, energy: Energy { bullet_ke: f.ke, armor_ke: f.kea, bullet_work: f.wb, armor_work: f.wa, head: f.eh, other: esum - f.ke - f.kea - f.wb - f.wa - f.eh }, head: cfg.head.as_ref().map(|h| { let top = |g: fn(&Frame) -> f64| meta.frames.iter().map(g).fold(0.0, f64::max); let depth = top(|f| f.deep); HeadResult { touched: top(|f| f.dent) > 0.2, dent: top(|f| f.dent), broken: top(|f| f.hole) > hurt || depth > 0.0, depth, through: depth > h.depth + 2.0, energy: top(|f| f.eh) } }) });
    if let Some(w) = &mut writer { w.finish()? } if let Err(e) = keep(&sim, &meta, &mut tracks, fired, esum, close) { say(Level::Warning, format!("The state for going on later was not saved: {e:#}")) } meta.status = "done".into(); meta.progress = 1.0; meta.wall = wall(); save(&meta, meta.frames.len())?; let r = meta.result.as_ref().unwrap(); let h = &sim.health; say(Level::Info, format!("Finished in {:.0} s: {}, {:.0} µs, {} steps", meta.wall, r.worst.verdict, sim.t, sim.steps)); say(Level::Info, format!("Energy at the end: {:.0} J moving and {:.0} J used up, of {:.0} J. {} particles left the grid", h.moving, h.used, h.given, h.lost)); Ok(meta)
}

/// inner face of the skin, if there is a head
fn skin_of(s: &Sim) -> Option<Back> { s.slabs.get(s.na).map(|b| Back::plane(s, b, b.nz - 1)) }

fn write_meta(d: &Path, m: &Meta) -> Result<()> {
    let tmp = d.join("meta.tmp"); std::fs::write(&tmp, serde_json::to_vec(m)?)?;
    for i in 0..30 { match std::fs::rename(&tmp, d.join("meta.json")) { Ok(_) => break, Err(e) if i == 29 => return Err(e.into()), _ => std::thread::sleep(std::time::Duration::from_millis(40)) } } Ok(()) // Windows: a reader may have it open
}
/// from the start, with steps half as long
fn again(cfg: &Config, lib: &Library, out: Option<&Path>, stop: &dyn Fn() -> Ask) -> Result<Meta> {
    say(Level::Warning, "The run starts over with shorter time steps"); if let Some(d) = out {
        // first tell the window that the recording is void, then remove it
        if let Ok(m) = crate::player::read_meta(d) { write_meta(d, &Meta { tries: cfg.tries + 1, status: "running".into(), frames: vec![], stages: vec![], progress: 0.0, result: None, ..m })? }
        for f in std::fs::read_dir(d)?.flatten() { let n = f.file_name(); let n = n.to_string_lossy(); if n.ends_with(".zst") || n.starts_with("static") { let _ = std::fs::remove_file(f.path()); } } }
    simulate(&Config { cfl: Some(0.4), tries: cfg.tries + 1, ..cfg.clone() }, lib, out, stop, None, None)
}

/// Goes on from the saved state in `out`; `cfg` may ask for a longer run than before.
pub fn resume(cfg: &Config, lib: &Library, out: &Path, stop: &dyn Fn() -> Ask) -> Result<Meta> {
    let s = state::load(out)?; let cfg = &Config { tries: s.notes.meta.tries, ..cfg.clone() }; match simulate(cfg, lib, Some(out), stop, None, Some(s)) { Err(e) if e.is::<Unstable>() => { let _ = std::fs::remove_file(out.join(state::FILE)); again(cfg, lib, Some(out), stop) } r => r }
}

/// As `simulate`, but a run that goes unstable is repeated with shorter time steps.
pub fn simulate_safe(cfg: &Config, lib: &Library, out: Option<&Path>, stop: &dyn Fn() -> Ask) -> Result<Meta> {
    match simulate(cfg, lib, out, stop, None, None) { Err(e) if e.is::<Unstable>() => again(cfg, lib, out, stop), r => r }
}
