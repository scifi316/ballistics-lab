//! What is happening to each layer around the impact at one moment, worked out from the recorded particles.
use crate::{player::{Picture, Static}, record::Meta};

#[derive(Clone, Copy, PartialEq, Debug)] pub enum Kind { Metal, Fibre, Ceramic, Foam }
#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)] pub enum Level { Calm, Load, Bend, Break, Gone }
/// `z0`, `z1`: place along the flight path, mm; `mat`: index into the run's materials
pub struct Part { pub mat: usize, pub kind: Kind, pub z0: f64, pub z1: f64, slices: Vec<Vec<u32>> }
/// Particles near the path of one shot, sorted into layers and, within a layer, into slices from front to back.
pub struct Zones { pub parts: Vec<Part>, bullet: Vec<u32> }
#[derive(Clone, Debug)] pub struct State { pub word: &'static str, pub level: Level, /// permanent strain that all but 5 % of the zone stay below; 1 = 100 %
    pub strain: f32, /// broken share of the zone
    pub broken: f32 }

impl Zones {
    /// layers with their materials, front to back, then skin and flesh of the head
    pub fn layers(m: &Meta) -> Vec<(usize, f64, f64)> {
        let find = |role: &str, id: &str| m.materials.iter().position(|q| q.text("role") == role && q.text("id") == id).unwrap_or(0); let mut v: Vec<_> = m.layers.iter().filter(|l| m.head.as_ref().is_none_or(|h| l.z0 < h.z - 1e-6)).map(|l| (find("a", &l.mat), l.z0, l.z1)).collect();
        if let Some(h) = &m.head { let f: Vec<usize> = (0..m.materials.len()).filter(|&i| m.materials[i].text("role") == "h").collect(); if let (Some(a), Some(b)) = (f.first(), f.last()) { v.push((*a, h.z, h.z + h.skin)); v.push((*b, h.z + h.skin, h.z + h.depth)) } } v
    }
    pub fn new(m: &Meta, s: &Static, shot: usize) -> Zones {
        let q = &m.shots[shot.min(m.shots.len() - 1)]; let d = q.dia.max(4.0); let slope = |i: usize| if q.d.len() == 3 && q.d[2].abs() > 1e-6 { q.d[i] / q.d[2] } else { 0.0 };
        let mut parts: Vec<Part> = Zones::layers(m).into_iter().map(|(mat, z0, z1)| Part { mat, z0, z1, kind: match m.materials.get(mat).map_or("", |q| q.kind()) { "fibre" => Kind::Fibre, "ceramic" => Kind::Ceramic, "foam" => Kind::Foam, _ => Kind::Metal }, slices: vec![vec![]; (((z1 - z0) / (2.0 * m.h).max(0.1)).round() as usize).clamp(1, 6)] }).collect();
        let mut bullet = vec![]; for (i, r) in s.rest.iter().enumerate() {
            if s.tag[i] & 64 != 0 { if (r[0] as f64 / 65534.0 * m.ext[0] - m.xs - q.x).hypot(r[1] as f64 / 65534.0 * m.ext[1] - m.ys - q.y) < 0.5 { bullet.push(i as u32) } continue } let p = [0, 1, 2].map(|k| r[k] as f64 / 65534.0 * m.ext[k]); let t = p[2] - m.front; if (p[0] - m.xs - q.x - t * slope(0)).hypot(p[1] - m.ys - q.y - t * slope(1)) > 0.8 * d { continue }
            if let Some(l) = parts.iter_mut().find(|l| p[2] >= l.z0 && p[2] < l.z1) { let n = l.slices.len(); let k = (((p[2] - l.z0) / (l.z1 - l.z0) * n as f64) as usize).min(n - 1); l.slices[k].push(i as u32) }
        }
        Zones { parts, bullet }
    }
    pub fn state(&self, p: &Picture) -> Vec<Option<State>> {
        // height along the flight path that the given share of these particles stays below
        let height = |v: &mut Vec<u16>, q: f64| if v.len() < 8 { None } else { let k = ((v.len() - 1) as f64 * q) as usize; Some(*v.select_nth_unstable(k).1) }; let z = |i: u32| { let a = &p.points[12 * i as usize..12 * i as usize + 6]; let g = |k: usize| u16::from_le_bytes([a[2 * k], a[2 * k + 1]]); (g(0) != 65535).then(|| g(2)) };
        let mid = height(&mut self.bullet.iter().filter_map(|&i| z(i)).collect(), 0.5);
        self.parts.iter().map(|l| {
            let n: usize = l.slices.iter().map(Vec::len).sum(); if n < 8 { return None } let dead = if l.kind == Kind::Fibre { 200 } else { 250 }; let (mut strain, mut load, mut all, mut part, mut least, mut most) = ([0u32; 256], 0, 0, 0, 1f32, 0f32);
            for s in &l.slices { if s.is_empty() { continue } let mut b = 0; for &i in s { let a = &p.points[12 * i as usize..12 * i as usize + 12]; let gone = a[0] == 255 && a[1] == 255; if gone || a[10] >= dead { b += 1 } if a[10] >= 40 { part += 1 } if a[7] >= 70 { load += 1 } strain[a[8] as usize] += 1 } all += b; let f = b as f32 / s.len() as f32; least = least.min(f); most = most.max(f) }
            let mut c = 0; let top = (0..256).find(|&v| { c += strain[v]; c as f32 >= 0.95 * n as f32 }).unwrap_or(0) as f32 / 255.0; let e = 3.0 * top * top; let share = |k: usize| k as f32 / n as f32; use Level::*;
            let (word, level) = match l.kind {
                Kind::Ceramic => if least > 0.5 { ("Crushed", Gone) } else if most > 0.08 { ("Cracking", Break) } else if share(load) > 0.05 { ("Under load", Load) } else { ("Intact", Calm) },
                Kind::Fibre => if least > 0.35 { ("Torn through", Gone) } else if most > 0.08 { ("Fibers breaking", Break) } else if share(part) > 0.1 { ("Plies separating", Bend) } else if e > 0.01 { ("Straining", Bend) } else if share(load) > 0.05 { ("Under load", Load) } else { ("Intact", Calm) },
                Kind::Foam => if e > 0.2 { ("Crushed", Gone) } else if e > 0.01 { ("Compressing", Bend) } else { ("Intact", Calm) },
                Kind::Metal => if least > 0.35 { ("Broken through", Gone) } else if most > 0.08 { ("Tearing", Break) } else if e > 0.08 { ("Denting", Bend) } else if e > 0.005 { ("Straining", Bend) } else if share(load) > 0.05 { ("Under load", Load) } else { ("Intact", Calm) },
            };
            // most of the bullet is past the material around its path: it is through, however little of that has failed
            let past = mid.zip(height(&mut l.slices.iter().flatten().filter_map(|&i| z(i)).collect(), 0.8)).is_some_and(|(b, l)| b > l.saturating_add(60)); let (word, level) = if past && level > Load && !(l.kind == Kind::Ceramic && level == Gone) { (if l.kind == Kind::Fibre { "Torn through" } else { "Broken through" }, Gone) } else { (word, level) }; Some(State { word, level, strain: e, broken: share(all) })
        }).collect()
    }
}
