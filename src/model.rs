//! Settings, materials and bullet shapes. Lengths in mm, masses of bullets in g, speeds in m/s, times in microseconds.
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{collections::BTreeMap, path::Path};

/// longest run time after the last shot, us
pub const LONGEST: f64 = 10000.0;
pub type Obj = Map<String, Value>;

/// A material as stored on disk: name, kind, colour, source and its numbers. The numbers differ by kind, so they stay in a map.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Material(pub Obj);
impl Material {
    pub fn get(&self, k: &str) -> f64 { self.opt(k).unwrap_or(0.0) }
    pub fn opt(&self, k: &str) -> Option<f64> { self.0.get(k).and_then(Value::as_f64) }
    pub fn text(&self, k: &str) -> &str { self.0.get(k).and_then(Value::as_str).unwrap_or("") }
    pub fn name(&self) -> &str { self.text("name") }
    pub fn kind(&self) -> &str { self.text("kind") }
    pub fn custom(&self) -> bool { self.0.get("custom").and_then(Value::as_bool).unwrap_or(false) }
    pub fn rgb(&self) -> [f32; 3] {
        let n = u32::from_str_radix(self.text("color").trim_start_matches('#'), 16).unwrap_or(0x888888);
        [(n >> 16 & 255) as f32 / 255., (n >> 8 & 255) as f32 / 255., (n & 255) as f32 / 255.]
    }
    pub fn mu(&self) -> Vec<f64> { self.0.get("mu").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default() }
    pub fn sound_speed(&self) -> f64 {
        let rho = self.get("rho");
        let mut k = if self.kind() == "ceramic" { self.get("K1") } else { rho * self.get("c0").powi(2) };
        if self.kind() == "foam" { k = k.max(self.get("Ks") * 4.0 * rho) }
        ((k + 4.0 / 3.0 * self.get("G") + if self.kind() == "fibre" { self.get("Ef") } else { 0.0 }) / rho).sqrt()
    }
}

#[derive(Clone)]
pub struct Library { pub xe: Vec<f64>, pub materials: Vec<(String, Material)>, pub bullets: Vec<(String, Bullet)> }
impl Library {
    pub fn load(user: &Path) -> Library {
        #[derive(Deserialize)]
        struct M { xe: Vec<f64>, materials: Map<String, Value> }
        let m: M = serde_json::from_str(include_str!("../assets/materials.json")).unwrap();
        let mut materials: Vec<(String, Material)> = m.materials.into_iter().map(|(k, v)| (k, serde_json::from_value(v).unwrap())).collect();
        if let Ok(d) = serde_json::from_str::<BTreeMap<String, Material>>(&std::fs::read_to_string(user).unwrap_or_default()) {
            for (k, mut v) in d { v.0.insert("custom".into(), true.into()); materials.retain(|x| x.0 != k); materials.push((k, v)) }
        }
        let b: Map<String, Value> = serde_json::from_str(include_str!("../assets/bullets.json")).unwrap();
        Library { xe: m.xe, materials, bullets: b.into_iter().map(|(k, v)| { let mut b: Bullet = serde_json::from_value(v).unwrap(); b.preset = k.clone(); (k, b) }).collect() }
    }
    pub fn mat(&self, k: &str) -> Option<&Material> { self.materials.iter().find(|x| x.0 == k).map(|x| &x.1) }
    pub fn bullet(&self, k: &str) -> Option<&Bullet> { self.bullets.iter().find(|x| x.0 == k).map(|x| &x.1) }
    pub fn save_user(user: &Path, id: &str, m: Option<&Material>) -> Result<()> {
        let mut d: BTreeMap<String, Material> = serde_json::from_str(&std::fs::read_to_string(user).unwrap_or_default()).unwrap_or_default();
        match m { Some(m) => { d.insert(id.into(), m.clone()); } None => { d.remove(id); } }
        if let Some(p) = user.parent() { std::fs::create_dir_all(p)? }
        std::fs::write(user, serde_json::to_string_pretty(&d)?)?; Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Bullet {
    pub name: String, pub group: String, pub nose: String, pub nose_len: f64, pub meplat: f64, pub boattail: f64, pub jacket_t: f64, pub base_jacket: bool, pub cav_d: f64, pub cav_depth: f64,
    pub core: String, pub jacket: String, pub pen: String, pub pen_d: f64, pub pen_len: f64, pub pen_off: f64, pub pen_tip: f64, pub d: f64, pub mass: f64, pub v: f64, pub preset: String, /// where the figures come from
    #[serde(skip_serializing_if = "String::is_empty")] pub source: String,
}
impl Default for Bullet {
    fn default() -> Self {
        Bullet { name: String::new(), group: String::new(), nose: "round".into(), nose_len: 0.7, meplat: 0.0, boattail: 0.0, jacket_t: 0.45, base_jacket: false, cav_d: 0.0, cav_depth: 0.0, core: "lead".into(), jacket: "jacket".into(),
            pen: String::new(), pen_d: 0.0, pen_len: 0.0, pen_off: 0.0, pen_tip: 0.0, d: 9.02, mass: 8.035, v: 398.0, preset: String::new(), source: String::new() }
    }
}
impl Bullet {
    pub fn radius(&self, s: f64, l: f64) -> f64 {
        if s < 0.0 || s > l { return 0.0 }
        let r = self.d / 2.0; let ln = (self.nose_len * self.d).max(1e-3); let rm = self.meplat * r;
        if self.nose == "sphere" { return (r * r - (s - r).powi(2)).max(0.0).sqrt() }
        let u = (s / ln).clamp(0.0, 1.0);
        let mut q = match self.nose.as_str() {
            "ogive" => { let rho = (r * r + ln * ln) / (2.0 * r); ((rho * rho - (ln * (1.0 - u)).powi(2)).max(0.0).sqrt() + r - rho).max(rm) }
            "cone" => rm + (r - rm) * u,
            "flat" => r,
            _ => rm + (r - rm) * (1.0 - (1.0 - u).powi(2)).sqrt(),
        };
        if self.boattail > 0.0 { q = q.min(r - (s - (l - self.boattail * self.d)).max(0.0) * 9f64.to_radians().tan()) }
        q
    }
    /// 0 empty, 1 core, 2 jacket, 3 hard insert; s = distance behind the tip, r = distance from the axis
    pub fn region(&self, s: f64, r: f64, l: f64) -> usize {
        let inside = r < self.radius(s, l); let mut o = inside as usize; let t = self.jacket_t;
        if t > 0.0 && inside {
            let soft = self.cav_d == 0.0 && self.meplat > 0.0 && self.name.contains("JSP");
            let ri = self.radius(s - if soft { 0.0 } else { t }, l) - t;
            if !(r < ri && (s < l - t || !self.base_jacket)) { o = 2 }
            if soft && s < 0.35 * self.nose_len * self.d { o = 1 }
        }
        if inside && !self.pen.is_empty() && self.pen_d > 0.0 {
            let q = s - self.pen_off; let rp = self.pen_d / 2.0 * (0.12 + 0.88 * q / self.pen_tip.max(1e-3)).clamp(0.0, 1.0);
            if q > 0.0 && q < self.pen_len && r < rp { o = 3 }
        }
        if self.cav_d > 0.0 && self.cav_depth > 0.0 && r < self.cav_d / 2.0 * (1.0 - s / self.cav_depth).clamp(0.0, 1.0).powf(0.6) { o = 0 }
        o
    }
    pub fn volumes(&self, l: f64) -> [f64; 4] {
        let n = 260; let (ds, dr) = (l / (2 * n) as f64, self.d / 2.0 / n as f64); let mut v = [0.0; 4];
        for i in 0..2 * n { for j in 0..n { let r = (j as f64 + 0.5) * dr; v[self.region((i as f64 + 0.5) * ds, r, l)] += std::f64::consts::TAU * r * dr * ds } }
        v
    }
    /// Length that gives the asked-for mass. rho: core, jacket, insert
    pub fn length(&self, rho: [f64; 3]) -> Result<f64> {
        static SEEN: std::sync::Mutex<Vec<(String, f64)>> = std::sync::Mutex::new(vec![]); let k = format!("{self:?}{rho:?}"); if let Some(q) = SEEN.lock().unwrap().iter().find(|q| q.0 == k) { return Ok(q.1) }
        let l = self.find_length(rho)?; let mut s = SEEN.lock().unwrap(); if s.len() > 40 { s.remove(0); } s.push((k, l)); Ok(l)
    }
    fn find_length(&self, rho: [f64; 3]) -> Result<f64> {
        if self.nose == "sphere" { return Ok(self.d) }                       // a ball's weight follows from its size
        if !(self.d > 0.5 && self.mass > 0.0) { bail!("Bullet diameter and mass must be above zero") }
        let f = |l: f64| { let v = self.volumes(l); v[1] * rho[0] + v[2] * rho[1] + v[3] * rho[2] - self.mass * 1000.0 };
        let (mut lo, mut hi) = (self.d * 0.15, self.d * 12.0);
        if f(hi) < 0.0 { bail!("Bullet mass is too large for this diameter and material") }
        if f(lo) > 0.0 { bail!("Bullet mass is too small for this diameter and material") }
        for _ in 0..26 { let m = (lo + hi) / 2.0; if f(m) < 0.0 { lo = m } else { hi = m } }
        let l = (lo + hi) / 2.0;
        if !self.pen.is_empty() && self.pen_off + self.pen_len > l + 0.01 { bail!("The hard insert does not fit: the bullet is {l:.1} mm long") }
        Ok(l)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Tile { pub pattern: String, pub size: f64, pub gap: f64, pub dx: f64, pub dy: f64 }
impl Default for Tile { fn default() -> Self { Tile { pattern: "none".into(), size: 30.0, gap: 0.3, dx: 0.0, dy: 0.0 } } }

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Layer { pub mat: String, pub t: f64, pub gap: f64, pub bond: f64, #[serde(skip_serializing_if = "Option::is_none")] pub tile: Option<Tile> }
impl Layer { pub fn tiled(&self) -> Option<&Tile> { self.tile.as_ref().filter(|t| t.pattern != "none") } }

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Sheet { pub shape: String, pub w: f64, pub h: Option<f64>, pub r: f64 }
impl Default for Sheet { fn default() -> Self { Sheet { shape: "rect".into(), w: 100.0, h: Some(100.0), r: 15.0 } } }

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Shot { pub x: f64, pub y: f64, pub angle: f64, pub dir: f64, pub yaw: f64, pub v: Option<f64>, pub delay: Option<f64>, pub bullet: Option<Bullet> }

/// A block of skin and flesh where the head would be: `standoff` behind the armour.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Head { /// skin and flesh together, mm
    pub depth: f64, pub skin: f64, pub skin_mat: String, pub flesh_mat: String }
impl Default for Head { fn default() -> Self { Head { depth: 50.0, skin: 2.0, skin_mat: "skin".into(), flesh_mat: "gel".into() } } }

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub name: String, pub kind: String, pub dx: f64, pub edge: String, pub standoff: f64, pub behind: f64, pub tmax: f64, pub interval: f64, pub friction: f64,
    pub bullet: Bullet, pub layers: Vec<Layer>, pub sheet: Option<Sheet>, pub shots: Vec<Shot>, pub v: f64, pub materials: BTreeMap<String, Material>, pub created: f64,
    /// refine only around the shot being fired
    pub staged: bool,
    /// solid material kept in the recording around each impact, in million particles
    pub solid: f64,
    /// frames are recorded this many times as often in the first 40 us after a shot is fired
    pub impact: f64,
    /// every shot is followed for at least this long, us, to show what happens after the outcome is clear
    pub least: f64,
    /// follow the last shot for exactly this long, us; without it a run ends once the outcome is clear
    #[serde(skip_serializing_if = "Option::is_none")] pub run: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub head: Option<Head>,
    #[serde(skip_serializing_if = "Option::is_none")] pub parent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")] pub vlo: Option<f64>, #[serde(skip_serializing_if = "Option::is_none")] pub vhi: Option<f64>, #[serde(skip_serializing_if = "Option::is_none")] pub steps: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub cfl: Option<f64>, /// how often this run was started over with shorter steps
    #[serde(skip)] pub tries: u32, #[serde(skip_serializing_if = "Option::is_none")] pub fine: Option<f64>, pub full: bool, pub nosym: bool,
    // settings files of the first version
    #[serde(skip_serializing)] pub panel: Option<f64>, #[serde(skip_serializing)] pub angle: Option<f64>, #[serde(skip_serializing)] pub offset: Option<f64>, #[serde(skip_serializing)] pub yaw: Option<f64>,
}
impl Default for Config {
    fn default() -> Self {
        Config { name: String::new(), kind: "run".into(), tries: 0, dx: 0.4, edge: "frame".into(), standoff: 0.0, behind: 60.0, tmax: 400.0, interval: 4.0, friction: 0.15, bullet: Bullet::default(), layers: vec![], sheet: None, shots: vec![], v: 0.0,
            materials: BTreeMap::new(), created: 0.0, staged: true, solid: 0.5, impact: 1.0, least: 150.0, run: None, head: None, parent: None, vlo: None, vhi: None, steps: None, cfl: None, fine: None, full: false, nosym: false, panel: None, angle: None, offset: None, yaw: None }
    }
}
impl Config {
    /// Older settings files describe one shot on a square panel; bring them to the current form.
    pub fn normalize(&mut self) {
        if self.sheet.is_none() { let p = self.panel.unwrap_or(100.0); self.sheet = Some(Sheet { w: p, h: Some(p), ..Default::default() }) }
        if self.shots.is_empty() { self.shots.push(Shot { x: self.offset.unwrap_or(0.0), angle: self.angle.unwrap_or(0.0), yaw: self.yaw.unwrap_or(0.0), v: Some(self.v), ..Default::default() }) }
        self.shots.truncate(3); for s in &mut self.shots { if s.v.is_none() { s.v = Some(self.v) } }
        self.shots[0].delay = self.shots[0].delay.filter(|d| *d > 0.0);
        self.layers.retain(|l| l.t > 0.0);
    }
    pub fn check(&self) -> Result<()> {
        for (n, v, a, b) in [("Grid size", self.dx, 0.15, 3.0), ("Longest time", self.tmax, 20.0, 2000.0), ("Frame interval", self.interval, 0.5, 50.0), ("Space behind", self.behind, 10.0, 150.0)] { if !(a..=b).contains(&v) { bail!("{n} must be between {a} and {b}") } }
        if self.run.is_some_and(|t| !(20.0..=LONGEST).contains(&t)) { bail!("The run time must be between 20 and {LONGEST} us") }
        if let Some(h) = &self.head { if !(10.0..=150.0).contains(&h.depth) || !(0.5..=10.0).contains(&h.skin) || h.skin > h.depth - 5.0 { bail!("The head must be 10 to 150 mm deep, with 0.5 to 10 mm of skin") } if !(0.0..=150.0).contains(&self.standoff) { bail!("The gap to the head must be 0 to 150 mm") } }
        if self.layers.is_empty() { bail!("Add at least one armor layer") }
        let s = self.sheet.as_ref().unwrap(); for v in [s.w, s.h.unwrap_or(s.w)] { if !(20.0..=600.0).contains(&v) { bail!("The sheet must be 20 to 600 mm across") } }
        for s in &self.shots { if !(20.0..=2000.0).contains(&s.v.unwrap_or(0.0)) { bail!("Speed must be between 20 and 2000 m/s") } if !(0.0..=75.0).contains(&s.angle) { bail!("Shot angle must be between 0 and 75 degrees") } }
        for l in &self.layers { if l.tiled().is_some_and(|t| t.size < 5.0 || t.gap < 0.0) { bail!("Tiles must be at least 5 mm") } if l.gap < 0.0 || l.bond < 0.0 { bail!("Gaps and glue strength cannot be negative") } }
        Ok(())
    }
}
