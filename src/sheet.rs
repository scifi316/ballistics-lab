//! Sheet outlines, tile patterns and the graded grid. Panel coordinates: mm, origin at the panel centre.
use crate::model::{Sheet, Tile};
const S3: f64 = 1.7320508075688772;

impl Sheet {
    /// half width and half height of the bounding box
    pub fn half(&self) -> (f64, f64) { let w = self.w / 2.0; match self.shape.as_str() { "circle" => (w, w), "hexagon" => (w, w * 2.0 / S3), _ => (w, self.h.unwrap_or(self.w) / 2.0) } }
    fn corner(&self) -> f64 { let (a, b) = self.half(); if self.shape == "rounded" { self.r.clamp(0.0, a.min(b)) } else { 0.0 } }
    /// distance to the outline, negative inside
    pub fn sdf(&self, x: f64, y: f64) -> f64 {
        let (a, b) = self.half(); let (x, y) = (x.abs(), y.abs());
        match self.shape.as_str() {
            "circle" => x.hypot(y) - a,
            "hexagon" => x.max(x * 0.5 + y * S3 / 2.0) - a,
            _ => { let r = self.corner(); let (p, q) = (x - a + r, y - b + r); p.max(0.0).hypot(q.max(0.0)) + p.max(q).min(0.0) - r }
        }
    }
    pub fn area(&self) -> f64 {
        let (a, b) = self.half();
        match self.shape.as_str() { "circle" => std::f64::consts::PI * a * a, "hexagon" => 2.0 * S3 * a * a, _ => { let r = self.corner(); 4.0 * a * b - (4.0 - std::f64::consts::PI) * r * r } }
    }
}

pub fn colours(t: Option<&Tile>) -> usize { match t.map(|t| t.pattern.as_str()) { Some("square") => 4, Some("brick") | Some("hex") => 3, _ => 1 } }

/// (distance to the tile's edge, negative inside; colour; tile id). Neighbouring tiles never share a colour, so each gets its own velocity field.
pub fn tile_at(t: Option<&Tile>, x: f64, y: f64) -> (f64, usize, i32) {
    let Some(t) = t else { return (-1e9, 0, 0) }; let (s, p) = (t.size, t.size + t.gap); let (x, y) = (x - t.dx, y - t.dy);
    if t.pattern == "hex" {
        let r = y / (p * S3 / 2.0); let cx = x / p - r / 2.0; let cz = r; let cy = -cx - cz; let rd = |v: f64| v.round_ties_even(); let (mut rx, ry, mut rz) = (rd(cx), rd(cy), rd(cz));
        let (dx, dy, dz) = ((rx - cx).abs(), (ry - cy).abs(), (rz - cz).abs());
        if dx > dy && dx > dz { rx = -ry - rz } if dz >= dy && dz >= dx { rz = -rx - ry }
        let u = x - p * (rx + rz / 2.0); let v = y - p * S3 / 2.0 * rz; let d = u.abs().max((u * 0.5 + v * S3 / 2.0).abs().max((u * 0.5 - v * S3 / 2.0).abs()));
        (d - s / 2.0, ((rx - rz) as i64).rem_euclid(3) as usize, rx as i32 * 4096 + rz as i32)
    } else {
        let iy = (y / p + 0.5).floor(); let odd = (iy as i64).rem_euclid(2); let off = if t.pattern == "brick" { odd as f64 * p / 2.0 } else { 0.0 }; let ix = ((x - off) / p + 0.5).floor();
        let d = (x - off - ix * p).abs().max((y - iy * p).abs()); let (i, j) = (ix as i64, iy as i64);
        let c = if t.pattern == "square" { i.rem_euclid(2) + 2 * odd } else { ((i - (j - odd).div_euclid(2)) - j).rem_euclid(3) };
        (d - s / 2.0, c as usize, (i * 4096 + j) as i32)
    }
}

/// Knots of one axis. Cells are dx wide inside the `fine` intervals and widen by `grow` per mm outside, up to ratio*dx.
/// With `sym`, zero is a mirror plane sitting on node 5. Returns the knots, still in panel coordinates.
pub fn axis(lo: f64, hi: f64, fine: &[(f64, f64)], dx: f64, sym: bool) -> Vec<f64> {
    let (grow, ratio) = (0.08, 4.0);
    let size = |x: f64| { let d = fine.iter().map(|&(a, b)| (a - x).max(x - b).max(0.0)).fold(f64::MAX, f64::min); dx * (1.0 + grow * d).min(ratio) };
    let c0 = if sym { 0.0 } else { ((fine[0].0 + fine[0].1) / 2.0).max(lo).min(hi) };
    let mut up = vec![c0 + dx / 2.0]; while *up.last().unwrap() < hi + 2.0 { let u = *up.last().unwrap(); up.push(u + size(u)) }
    let mut dn = vec![c0 - dx / 2.0];
    if sym { for _ in 0..5 { let u = *dn.last().unwrap(); dn.push(u - dx) } }
    else { while *dn.last().unwrap() > lo - 2.0 { let u = *dn.last().unwrap(); dn.push(u - size(u)) } for _ in 0..5 { let n = dn.len(); dn.push(2.0 * dn[n - 1] - dn[n - 2]) } }
    let more = |up: &mut Vec<f64>| { let n = up.len(); up.push(2.0 * up[n - 1] - up[n - 2]) };
    for _ in 0..6 { more(&mut up) } while (up.len() + dn.len() - 1) % 4 != 0 { more(&mut up) }
    dn.reverse(); dn.extend(up); dn
}

pub fn interp(x: f64, xp: &[f64], fp: &[f64]) -> f64 {
    let n = xp.len(); if x <= xp[0] { return fp[0] } if x >= xp[n - 1] { return fp[n - 1] }
    let i = xp.partition_point(|&v| v <= x).max(1) - 1; let i = i.min(n - 2); fp[i] + (x - xp[i]) / (xp[i + 1] - xp[i]) * (fp[i + 1] - fp[i])
}
/// edges of particle boxes between a and b: two boxes per cell, following the cell sizes
pub fn lattice(k: &[f64], a: f64, b: f64) -> Vec<f64> {
    let x: Vec<f64> = k.windows(2).map(|w| (w[0] + w[1]) / 2.0).collect(); let xi: Vec<f64> = (0..x.len()).map(|i| i as f64).collect();
    let (p, q) = (interp(a, &x, &xi), interp(b, &x, &xi)); let n = (((q - p) * 2.0).round() as usize).max(1);
    let mut e: Vec<f64> = (0..=n).map(|i| interp(p + (q - p) * i as f64 / n as f64, &xi, &x)).collect(); e[0] = a; e[n] = b; e
}
