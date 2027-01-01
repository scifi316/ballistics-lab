//! Builds particles and grid from the settings and steps the solver.
use crate::{log::{say, Level}, gpu::{self, col, Gpu, Grid, Mat}, model::*, sheet};
use anyhow::{bail, Result};
use rayon::prelude::*;

/// most velocity fields the solver can keep apart
const FIELDS: usize = 16;
pub const CFL: f64 = 0.8; // share of the stability limit; results were the same from .4 to .85

/// one shot, worked out
#[derive(Clone)]
pub struct Fired { pub b: Bullet, pub l: f64, pub r: f64, pub d: [f64; 3], pub a: [f64; 3], pub x: f64, pub y: f64, pub v: f64, pub delay: Option<f64>, pub ang: f64, pub start: usize, pub n: usize, pub mass: Vec<f64>, pub off: Vec<[f32; 2]> }

/// Particle columns of the armour, seen from the front: a grid of boxes, fine where shots land.
#[derive(Clone, Default)]
pub struct Lattice { pub gx: Vec<f64>, pub gy: Vec<f64>, pub wx: Vec<f64>, pub wy: Vec<f64> }
impl Lattice {
    fn new(ex: &[f64], ey: &[f64], ox: f64, oy: f64) -> Lattice { let c = |e: &[f64], o: f64| (e.windows(2).map(|w| (w[0] + w[1]) / 2.0 - o).collect::<Vec<_>>(), e.windows(2).map(|w| w[1] - w[0]).collect::<Vec<_>>()); let (gx, wx) = c(ex, ox); let (gy, wy) = c(ey, oy); Lattice { gx, gy, wx, wy } }
    pub fn at(&self, i: usize, j: usize) -> usize { i * self.gy.len() + j }
    pub fn len(&self) -> usize { self.gx.len() * self.gy.len() }
}
/// one armour layer on the current lattice
#[derive(Clone)]
pub struct Slab { pub n: usize, pub nz: usize, /// middle and height of each particle plane
    pub zs: Vec<(f64, f64)>, pub z0: f64, pub z1: f64, pub mat: String, pub m: usize, /// first particle of each column, -1 = no material
    pub lat: Vec<i32>, pub cols: Vec<(u32, u32)>, pub tid: Vec<i32>, pub fld: Vec<u8> }

pub struct Setup {
    pub cfg: Config, pub order: Vec<(char, String)>, pub mats: Vec<Material>, pub shots: Vec<Fired>, pub layers: Vec<Layer>, pub sheet: Sheet, pub half: (f64, f64), pub symx: bool, pub symy: bool, pub ox: f64, pub oy: f64, pub front: f64, pub back: f64, pub thick: f64, /// how far behind the armour the bulge can be followed
    pub deep: f64, /// front of the head and the part of the sheet it covers: x from, to, y from, to
    pub head: Option<(f64, [f64; 4])>,
    pub kz: Vec<f64>, /// knots of each stage
    pub knots: Vec<(Vec<f64>, Vec<f64>)>, /// stage in which each shot is fired
    pub stage_of: Vec<usize>, pub ext: [f64; 3], pub h: f64, pub base: Vec<usize>, pub grp: Vec<i32>, pub dt: f64,
}

fn materials(cfg: &Config, lib: &Library, k: &str) -> Result<Material> { match cfg.materials.get(k).or(lib.mat(k)) { Some(m) => Ok(m.clone()), None => bail!("Unknown material {k}") } }

impl Setup {
    pub fn new(cfg: &Config, lib: &Library) -> Result<Setup> {
        let mut cfg = cfg.clone(); cfg.normalize(); cfg.check()?; let dx = cfg.dx; let h = dx / 2.0; let sheet = cfg.sheet.clone().unwrap(); let layers = cfg.layers.clone(); let half = sheet.half();
        let (mut order, mut mats) = (vec![], vec![]);
        let mut add = |role: char, k: &str| -> Result<()> { if !order.contains(&(role, k.to_string())) { mats.push(materials(&cfg, lib, k)?); order.push((role, k.to_string())) } Ok(()) }; // bullet and armour keep separate entries even for the same material
        let mut shots = vec![];
        for s in &cfg.shots {
            let b = s.bullet.clone().unwrap_or(cfg.bullet.clone()); let (th, ph, yw) = (s.angle.to_radians(), s.dir.to_radians(), s.yaw.to_radians());
            if sheet.sdf(s.x, s.y) > 0.0 { bail!("A shot lands outside the sheet") }
            let rho = |k: &str| materials(&cfg, lib, k).map(|m| m.get("rho")); let l = b.length([rho(&b.core)?, rho(&b.jacket)?, rho(if b.pen.is_empty() { &b.core } else { &b.pen })?])?;
            add('b', &b.core)?; if b.jacket_t > 0.0 { add('b', &b.jacket)? } if !b.pen.is_empty() { add('b', &b.pen)? }
            let dir = |q: f64| [q.sin() * ph.cos(), q.sin() * ph.sin(), q.cos()];
            shots.push(Fired { l, r: b.d / 2.0, d: dir(th), a: dir(th + yw), x: s.x, y: s.y, v: s.v.unwrap() * 1e-3, delay: s.delay, ang: th, b, start: 0, n: 0, mass: vec![], off: vec![] });
        }
        for l in &layers { add('a', &l.mat)? } if let Some(h) = &cfg.head { add('h', &h.skin_mat)?; add('h', &h.flesh_mat)? }
        // mirror planes, where the whole set-up allows them
        let square = layers.iter().all(|l| l.tiled().is_none_or(|t| t.dx == 0.0 && t.dy == 0.0 && t.pattern != "brick"));
        let flat = |i: usize| shots.iter().all(|s| [s.x, s.y][i].abs() < 1e-6 && s.d[i].abs() < 1e-6 && s.a[i].abs() < 1e-6); let (symx, symy) = (square && !cfg.nosym && flat(0), square && !cfg.nosym && flat(1));
        // fine cells around each impact, the way in, and the way out
        let thick: f64 = layers.iter().map(|l| l.t + l.gap).sum(); let far = cfg.head.as_ref().map_or(0.0, |h| cfg.standoff + h.depth); let mut zmin = 0f64; let mut fine: Vec<[(f64, f64); 2]> = vec![];
        for s in &shots {
            let e = |i: usize| (1.0 - s.a[i] * s.a[i]).max(0.0).sqrt() * s.r + s.a[i].abs() * s.l / 2.0; let room = 2.0 * e(2) + dx; zmin = zmin.max(room); let r = cfg.fine.unwrap_or((2.4 * s.b.d).max(20.0));
            let f = |c: f64, i: usize| { let t = s.d[i] / s.d[2]; let p = c - t * room; let q = c + t * (thick + 10.0).min(25.0).max(if far > 0.0 { (thick + far).min(60.0) } else { 0.0 }); ((c - r).min(p - e(i) - 2.0).min(q - r * 0.6), (c + r).max(p + e(i) + 2.0).max(q + r * 0.6)) };
            fine.push([f(s.x, 0), f(s.y, 1)]);
        }
        // a new stage starts with every shot that waits for the panel to settle; only the shots of a stage get fine cells
        let mut stage_of = vec![0; shots.len()]; for i in 1..shots.len() { stage_of[i] = stage_of[i - 1] + (cfg.staged && shots[i].delay.is_none() && !(symx || symy)) as usize }
        // the head reaches 50 mm beyond the bullets' paths, but not past the sheet
        let cover = cfg.head.as_ref().map(|_| { let f = |i: usize| shots.iter().flat_map(|s| { let (c, t) = ([s.x, s.y][i], s.d[i] / s.d[2]); [c + t * (thick + cfg.standoff), c + t * (thick + far)] }).fold((f64::MAX, f64::MIN), |a, v| (a.0.min(v), a.1.max(v))); let (x, y) = (f(0), f(1)); [x.0 - 50.0, x.1 + 50.0, y.0 - 50.0, y.1 + 50.0] });
        let ext = |i: usize, sym: bool, a: f64| (fine.iter().map(|f| f[i].0).fold(-a, f64::min) * (!sym as u8 as f64), fine.iter().map(|f| f[i].1).fold(a, f64::max)); let (ax, ay) = (ext(0, symx, half.0), ext(1, symy, half.1));
        let mut knots: Vec<(Vec<f64>, Vec<f64>)> = (0..=*stage_of.last().unwrap()).map(|q| { let f = |i: usize| -> Vec<(f64, f64)> { fine.iter().zip(&stage_of).filter(|x| *x.1 == q).map(|x| x.0[i]).collect() }; (sheet::axis(ax.0, ax.1, &f(0), dx, symx), sheet::axis(ay.0, ay.1, &f(1), dx, symy)) }).collect();
        let (ox, oy) = knots.iter().fold((f64::MIN, f64::MIN), |o, k| (o.0.max(-k.0[0]), o.1.max(-k.1[0]))); for k in &mut knots { k.0.iter_mut().for_each(|x| *x += ox); k.1.iter_mut().for_each(|y| *y += oy) }
        let front = 5.0 * dx + zmin + 4.0; // room behind for a bullet that goes through, so that it stays in the picture
        let room = cfg.behind.max((shots.iter().map(|s| s.v).fold(0.0, f64::max) * cfg.least * 0.8).min(150.0)).max(if far > 0.0 { far + 15.0 } else { 0.0 }); let end = front + thick + room + 5.0 * dx; let nz = (end / dx / 4.0).ceil() as usize * 4; let mut kz: Vec<f64> = (0..=nz).map(|i| i as f64 * dx).collect();
        if let Some(h) = &cfg.head { // cells get up to twice as deep below the skin: flesh is soft and there is a lot of it
            let fine = front + thick + cfg.standoff + h.skin; kz.truncate((fine / dx).ceil() as usize + 1); let mut w = dx; while *kz.last().unwrap() < end || (kz.len() - 1) % 4 != 0 { w = (w * 1.08).min(2.0 * dx); kz.push(kz.last().unwrap() + w) } } let nz = kz.len() - 1; let deep = cfg.behind.max(far);
        // each layer has a group of its own, so that pieces of any two layers can touch; tiles of one layer get separate fields by colour
        let tally = |ng: usize| { let mut c = vec![1; ng]; for (i, l) in layers.iter().enumerate() { c[i % ng] = c[i % ng].max(sheet::colours(l.tiled())) } c }; let mut c = tally(layers.len()); if layers.len() > 3 && c.iter().sum::<usize>() > FIELDS - 2 { c = tally(3) }
        let mut base = vec![]; let mut grp = vec![0]; for (g, &n) in c.iter().enumerate() { base.push(grp.len()); grp.extend(vec![g as i32 + 1; n]) } if cfg.head.is_some() { grp.push(base.len() as i32 + 1) }
        let ss = mats.iter().map(Material::sound_speed).fold(0.0, f64::max) + 1.5 * shots.iter().map(|s| s.v).fold(0.0, f64::max); // shocks run faster than sound
        let last = |f: fn(&(Vec<f64>, Vec<f64>)) -> &Vec<f64>| knots.iter().map(|k| *f(k).last().unwrap()).fold(0.0, f64::max); let ext = [last(|k| &k.0), last(|k| &k.1), kz[nz]]; let dt = cfg.cfl.unwrap_or(CFL) * dx / ss;
        let head = cover.map(|c| (front + thick + cfg.standoff, c)); Ok(Setup { deep, head, cfg, order, mats, shots, layers, sheet, half, symx, symy, ox, oy, front, back: front + thick, thick, kz, knots, stage_of, ext, h, base, grp, dt })
    }
    pub fn sym(&self) -> f64 { (1 + self.symx as u8) as f64 * (1 + self.symy as u8) as f64 }
    fn lattice0(&self) -> Lattice { let (a, b) = self.half; let k = &self.knots[0]; Lattice::new(&sheet::lattice(&k.0, self.ox - if self.symx { 0.0 } else { a }, self.ox + a), &sheet::lattice(&k.1, self.oy - if self.symy { 0.0 } else { b }, self.oy + b), self.ox, self.oy) }
    fn planes(&self, l: &Layer) -> usize { ((l.t / self.h).round() as usize).max(2) }
    fn at_head(&self, x: f64, y: f64) -> bool { self.head.is_some_and(|(_, c)| x > c[0] && x < c[1] && y > c[2] && y < c[3] && self.sheet.sdf(x, y) <= 0.0) }
    /// particle planes of the skin and of the flesh
    fn head_planes(&self) -> Vec<(String, f64, f64, Vec<(f64, f64)>)> {
        let (Some(h), Some((z, _))) = (&self.cfg.head, self.head) else { return vec![] };
        [(&h.skin_mat, z, z + h.skin), (&h.flesh_mat, z + h.skin, z + h.depth)].into_iter().map(|(m, a, b)| { let e = sheet::lattice(&self.kz, a, b); let e = if e.len() < 3 { vec![a, (a + b) / 2.0, b] } else { e }; (m.clone(), a, b, e.windows(2).map(|w| ((w[0] + w[1]) / 2.0, w[1] - w[0])).collect()) }).collect()
    }
    /// how many pieces each box splits into to match the cells of a stage
    fn split(&self, l: &Lattice, stage: usize) -> (Vec<usize>, Vec<usize>) {
        let f = |g: &[f64], w: &[f64], k: &[f64], o: f64| g.iter().zip(w).map(|(&g, &w)| { let i = (k.partition_point(|&v| v <= g + o) - 1).min(k.len() - 2); ((w / (k[i + 1] - k[i]) * 2.0).round() as usize).clamp(1, 8) }).collect();
        (f(&l.gx, &l.wx, &self.knots[stage].0, self.ox), f(&l.gy, &l.wy, &self.knots[stage].1, self.oy))
    }
    fn refine(l: &Lattice, s: &(Vec<usize>, Vec<usize>)) -> Lattice {
        let f = |g: &[f64], w: &[f64], n: &[usize]| { let (mut a, mut b) = (vec![], vec![]); for i in 0..g.len() { let q = w[i] / n[i] as f64; for c in 0..n[i] { a.push(g[i] - w[i] / 2.0 + (c as f64 + 0.5) * q); b.push(q) } } (a, b) }; let (gx, wx) = f(&l.gx, &l.wx, &s.0); let (gy, wy) = f(&l.gy, &l.wy, &s.1); Lattice { gx, gy, wx, wy }
    }
    /// particles in each stage, grid cells, expected seconds
    /// A pressure wave may not cross a cell within one step. It is fastest in ceramics, so only those need the shortest steps; other fields take 2, 4 or 8 of them at once.
    /// Of all shortest steps that are allowed, take the one that leaves the least to calculate. `of`: materials of each field, `n`: its particles.
    fn pace(&self, of: &[Vec<usize>], n: &[f64]) -> (f64, Vec<i32>) {
        let v = self.shots.iter().map(|q| q.v).fold(0.0, f64::max); let c = self.cfg.cfl.unwrap_or(CFL); let wave: Vec<f64> = of.iter().map(|m| c * self.cfg.dx / (m.iter().map(|&m| self.mats[m].sound_speed()).fold(0.0, f64::max) + 1.5 * v)).collect();
        // soft layers could take longer steps still, but there the shape would change too much in one step
        let lim: Vec<f64> = wave.iter().enumerate().map(|(f, l)| l.min(if self.head.is_some() && f == wave.len() - 1 { 0.38 } else { 0.19 } * c * self.cfg.dx / v)).zip(of).map(|(l, m)| if m.iter().any(|&m| self.mats[m].opt("fill").is_some()) { l.min(c * self.cfg.dx / 3.77) } else { l }).collect(); // flesh: no longer than in the tests it is tuned to
        let least = wave.iter().zip(n).filter(|x| *x.1 > 0.0).map(|x| *x.0).fold(f64::MAX, f64::min);
        // Only the head may take longer steps. Armor layers that press on each other for long gained energy at their border when one took longer steps than the other.
        let hf = if self.head.is_some() { wave.len() - 1 } else { usize::MAX }; let rate = |dt: f64| lim.iter().zip(n).enumerate().map(|(f, (l, n))| if f == hf && *n > 0.0 { 1 << (l / dt * (1.0 + 1e-9)).log2().floor().clamp(0.0, 3.0) as i32 } else { 1 }).collect::<Vec<i32>>(); let busy: f64 = n.iter().sum::<f64>() * 0.08;
        let work = |dt: f64| (busy + rate(dt).iter().zip(n).map(|(r, n)| n / *r as f64).sum::<f64>()) / dt; let dt = lim.iter().chain(&wave).flat_map(|l| (0..4).map(move |k| l / (1 << k) as f64)).filter(|&d| d <= least * (1.0 + 1e-9) && d > least * 0.5).min_by(|a, b| work(*a).total_cmp(&work(*b))).unwrap_or(least);
        (dt, rate(dt))
    }
    pub fn plan(&self) -> Plan {
        let mut lat = self.lattice0(); let (mut parts, mut secs) = (vec![], 2.0); let nh: usize = self.head_planes().iter().map(|p| p.3.len()).sum(); let last = *self.stage_of.last().unwrap(); let find = |r: char, k: &str| self.order.iter().position(|o| o.0 == r && o.1 == k).unwrap();
        let mut of = vec![vec![]; self.grp.len()]; of[0] = (0..self.mats.len()).filter(|&m| self.order[m].0 == 'b').collect(); for (i, l) in self.layers.iter().enumerate() { of[self.base[i % self.base.len()]].push(find('a', &l.mat)) } if let Some(h) = &self.cfg.head { of[self.grp.len() - 1] = vec![find('h', &h.skin_mat), find('h', &h.flesh_mat)] }
        for q in 0..self.knots.len() {
            if q > 0 { lat = Self::refine(&lat, &self.split(&lat, q)) }
            let zero = || vec![0usize; self.grp.len()]; let per = (0..lat.gx.len()).into_par_iter().map(|i| { let mut n = zero(); for j in 0..lat.gy.len() { if self.sheet.sdf(lat.gx[i], lat.gy[j]) <= 0.0 { for (k, l) in self.layers.iter().enumerate() { if sheet::tile_at(l.tiled(), lat.gx[i], lat.gy[j]).0 <= 1e-9 { n[self.base[k % self.base.len()]] += self.planes(l) } } if self.at_head(lat.gx[i], lat.gy[j]) { *n.last_mut().unwrap() += nh } } } n }).reduce(zero, |a, b| a.iter().zip(&b).map(|(a, b)| a + b).collect());
            let n: usize = per.iter().sum(); let mut some: Vec<f64> = per.iter().map(|&n| n as f64).collect(); some[0] = 1.0; let (dt, rate) = self.pace(&of, &some); let head = if self.head.is_some() { *some.last().unwrap() } else { 0.0 };
            let work = some.iter().zip(&rate).map(|(n, r)| n / *r as f64).sum::<f64>() - 0.5 * head / *rate.last().unwrap() as f64; // the head often sleeps for half of the run or more
            let us = self.cfg.tmax.min(240.0); let k = self.stage_of.iter().filter(|s| **s == q).count() as f64; let autos = (0..self.shots.len()).filter(|&i| self.stage_of[i] == q && i > 0 && self.shots[i].delay.is_none()).count() as f64;
            let span = if k > 1.0 && autos > 0.0 { us * k } else { us } + 24.0 * autos; let span = match self.cfg.run { Some(t) if q == last => span - us + t, _ => span }; secs += span / dt * (work * NS + n as f64 * 0.15e-9 + 1.6e-4) + n as f64 * 1e-6; parts.push(n);
        }
        let k = &self.knots[0]; Plan { cells: k.0.len() * k.1.len() * self.kz.len() * self.grp.len(), bytes: *parts.iter().max().unwrap() as f64 * 225.0 + 6e8, particles: parts, seconds: secs, minlayer: self.layers.iter().map(|l| l.t).fold(f64::MAX, f64::min) / self.cfg.dx }
    }
}
const NS: f64 = 0.45e-9;
#[derive(Clone, Debug, Default)] pub struct Plan { pub particles: Vec<usize>, pub cells: usize, pub bytes: f64, pub seconds: f64, pub minlayer: f64 }

pub struct Sim { pub s: Setup, pub gpu: Gpu, pub n: usize, /// bullet particles come first
    pub nb: usize, pub lat: Lattice, /// armour layers from front to back, then skin and flesh of the head
    pub slabs: Vec<Slab>, /// number of armour layers
    pub na: usize, pub stage: usize, pub t: f64, pub dt: f64, pub steps: u64, pub blocks: usize, left: i32, calls: u32, bond: (Vec<i32>, Vec<f32>, Vec<i32>), pub armour_mass: f64, pub top: f64, pub health: Health, /// short steps per step of each field
    pub rate: Vec<i32>, pub time: Option<[f64; 11]> }

/// see `Sim::geometry`
struct Geo { sp: (Vec<usize>, Vec<usize>), new: Lattice, px: Vec<usize>, py: Vec<usize>, from: Vec<u32>, slabs: Vec<Slab> }

fn info(mat: usize, fld: usize, flags: u32) -> f32 { f32::from_bits(mat as u32 | (fld as u32) << 8 | flags) }

impl Sim {
    pub fn new(mut s: Setup) -> Result<Sim> {
        let (dx, h) = (s.cfg.dx, s.h); let sym = s.sym(); let mut c: Vec<Vec<f32>> = vec![vec![]; col::N]; let role = |k: &str, r: char| s.order.iter().position(|o| o.0 == r && o.1 == k).unwrap();
        for q in &mut s.shots { // bullets
            let (l, r) = (q.l, q.r); let n = (((l / 2.0 + r + 1.0) / h).ceil() as i64) + 1; let lo = |m: bool| if m { 0 } else { -n }; let mut pts = vec![];
            for i in lo(s.symx)..n { for j in lo(s.symy)..n { for k in -n..n { let p = [(i as f64 + 0.5) * h, (j as f64 + 0.5) * h, (k as f64 + 0.5) * h]; let ax = p[0] * q.a[0] + p[1] * q.a[1] + p[2] * q.a[2]; let rr = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2] - ax * ax).max(0.0).sqrt(); if rr > r + 1e-9 || ax.abs() > l { continue } let g = q.b.region(l / 2.0 - ax, rr, l); if g > 0 { pts.push((p, g)) } } } }
            let zmax = pts.iter().map(|p| p.0[2]).fold(f64::MIN, f64::max); let zc = s.front - 0.6 * dx - zmax; let t = (zc - s.front) / q.d[2]; let ex = q.b.volumes(l); let tot: f64 = ex[1..].iter().sum(); let mut vol = [0.0; 4];
            for g in 1..4 { let k = pts.iter().filter(|p| p.1 == g).count(); if k > 0 { vol[g] = ex[g] / sym / k as f64 } else if ex[g] > 0.02 * tot { bail!("A bullet part is too thin for this resolution") } }
            let id = [0, role(&q.b.core, 'b'), if q.b.jacket_t > 0.0 { role(&q.b.jacket, 'b') } else { 0 }, if q.b.pen.is_empty() { 0 } else { role(&q.b.pen, 'b') }]; q.start = c[0].len(); q.n = pts.len();
            for (p, g) in pts {
                c[0].push((p[0] + s.ox + q.x + t * q.d[0]) as f32); c[1].push((p[1] + s.oy + q.y + t * q.d[1]) as f32); c[2].push((p[2] + zc) as f32); for i in 0..3 { c[col::VX + i].push((q.v * q.d[i]) as f32) }
                c[col::VOL].push(vol[g] as f32); c[col::INFO].push(info(id[g], 0, col::WAIT)); c[col::WMAX].push(1e9); q.mass.push(vol[g] * s.mats[id[g]].get("rho")); q.off.push([p[0] as f32, p[1] as f32]);
            }
        }
        let nb = c[0].len(); let lat = s.lattice0(); let (a, b) = (lat.gx.len(), lat.gy.len()); let mut inside = vec![false; a * b]; let mut sum = 0.0;
        for i in 0..a { for j in 0..b { if s.sheet.sdf(lat.gx[i], lat.gy[j]) <= 0.0 { inside[lat.at(i, j)] = true; sum += lat.wx[i] * lat.wy[j] } } }
        let fix = s.sheet.area() / sym / sum; // exact sheet weight on a stepped outline
        let mut z = s.front; let mut slabs: Vec<Slab> = vec![]; let mut bond = (vec![], vec![], vec![]); let mut armour_mass = 0.0;
        for (i, l) in s.layers.iter().enumerate() {
            z += l.gap; let nz = s.planes(l); let hz = l.t / nz as f64; let zs = (0..nz).map(|k| (z + (k as f64 + 0.5) * hz, hz)).collect(); let m = role(&l.mat, 'a'); let start = c[0].len(); let (mut la, mut tid, mut fld, mut cols) = (vec![-1; a * b], vec![0; a * b], vec![0u8; a * b], vec![]); let rho = s.mats[m].get("rho");
            for ci in 0..a { for cj in 0..b {
                let q = lat.at(ci, cj); let (d, co, id) = sheet::tile_at(l.tiled(), lat.gx[ci], lat.gy[cj]); if !inside[q] || d > 1e-9 { continue }
                la[q] = c[0].len() as i32; tid[q] = id; fld[q] = (s.base[i % s.base.len()] + co) as u8; cols.push((ci as u32, cj as u32)); let v = lat.wx[ci] * lat.wy[cj] * fix * hz; armour_mass += v * rho * nz as f64;
                for k in 0..nz { c[0].push((lat.gx[ci] + s.ox) as f32); c[1].push((lat.gy[cj] + s.oy) as f32); c[2].push((z + (k as f64 + 0.5) * hz) as f32); c[col::VOL].push(v as f32); c[col::INFO].push(info(m, fld[q] as usize, 0)); c[col::WMAX].push(1e9) }
            } }
            if cols.is_empty() { bail!("A tile pattern leaves no material") }
            if i > 0 && l.bond > 0.0 && l.gap == 0.0 { let pair = (i as i32 - 1) % 3; for &(x, y) in &cols { for k in 0..2 { bond.0.push(la[lat.at(x as usize, y as usize)] + k); bond.1.push(l.bond as f32 * 1e-3); bond.2.push(pair) } } }
            slabs.push(Slab { n: c[0].len() - start, nz, zs, z0: z, z1: z + l.t, mat: l.mat.clone(), m, lat: la, cols, tid, fld }); z += l.t;
        }
        let na = slabs.len(); let hf = s.grp.len() - 1; // skin and flesh share a velocity field, so they stay together
        for (mat, z0, z1, zs) in s.head_planes() {
            let start = c[0].len(); let m = role(&mat, 'h'); let mut q = Slab { n: 0, nz: zs.len(), zs, z0, z1, mat, m, lat: vec![-1; a * b], cols: vec![], tid: vec![0; a * b], fld: vec![0; a * b] };
            for ci in 0..a { for cj in 0..b { if !s.at_head(lat.gx[ci], lat.gy[cj]) { continue } let k = lat.at(ci, cj); q.lat[k] = c[0].len() as i32; q.fld[k] = hf as u8; q.cols.push((ci as u32, cj as u32));
                for (zc, hz) in &q.zs { c[0].push((lat.gx[ci] + s.ox) as f32); c[1].push((lat.gy[cj] + s.oy) as f32); c[2].push(*zc as f32); c[col::VOL].push((lat.wx[ci] * lat.wy[cj] * hz) as f32); c[col::INFO].push(info(m, hf, 0)); c[col::WMAX].push(1e9) } } }
            q.n = c[0].len() - start; slabs.push(q);
        }
        let n = c[0].len(); if n > i32::MAX as usize / 4 { bail!("Too many particles") }
        for k in [col::J, col::B0, col::B0 + 1, col::B0 + 2, col::A10, col::A20 + 1] { c[k] = vec![1.0; n] } c[col::T] = vec![293.0; n]; for i in 0..3 { c[col::VX + i].resize(n, 0.0) }
        c[col::AUX] = c[col::INFO].iter().map(|q| (s.mats[(q.to_bits() & 255) as usize].kind() == "foam") as u8 as f32).collect(); c[col::PID] = (0..n).map(|i| f32::from_bits(i as u32)).collect();
        let gpu = Gpu::new(); let (dt, nf) = (s.dt, s.grp.len()); let mut o = Sim { s, gpu, n, nb, lat, slabs, na, stage: 0, t: 0.0, dt, steps: 0, blocks: 0, left: 0, calls: 0, bond, armour_mass, time: None, top: 0.0, health: Health::default(), rate: vec![1; nf] }; o.pace(&c[col::INFO]);
        o.gpu.mats(&o.s.mats.iter().map(Mat::new).collect::<Vec<_>>())?; o.send_grid()?; o.upload(&c)?; Ok(o)
    }
    /// materials of each velocity field
    fn stuff(&self) -> Vec<Vec<usize>> {
        let mut of = vec![vec![]; self.s.grp.len()]; of[0] = (0..self.s.mats.len()).filter(|&m| self.s.order[m].0 == 'b').collect(); for l in &self.slabs { for &(x, y) in &l.cols { let f = l.fld[self.lat.at(x as usize, y as usize)] as usize; if !of[f].contains(&l.m) { of[f].push(l.m) } } } of
    }
    fn pace(&mut self, info: &[f32]) {
        let mut n = vec![0f64; self.s.grp.len()]; for q in info { n[(q.to_bits() >> 8 & 255) as usize] += 1.0 } if std::env::var("BL_ONE").is_err() { (self.dt, self.rate) = self.s.pace(&self.stuff(), &n) }
    }
    /// the same step for everything, as in versions up to 1.2.1
    pub fn single(&mut self) -> Result<()> { let dt = self.s.dt; self.rate.fill(1); self.set_dt(dt) }
    /// short steps after which every field has finished a step of its own
    pub fn unit(&self) -> usize { self.rate.iter().copied().max().unwrap_or(1) as usize }
    fn upload(&mut self, c: &[Vec<f32>]) -> Result<()> { self.gpu.particles(self.n, c, self.dt)?; self.gpu.set_dt(self.dt, &self.rate)?; self.gpu.bonds(&self.bond.0, &self.bond.1, &self.bond.2) }
    pub fn set_dt(&mut self, dt: f64) -> Result<()> { assert!(self.steps == 0); self.dt = dt; self.gpu.set_dt(dt, &self.rate) }
    fn send_grid(&self) -> Result<()> {
        let s = &self.s; let (kx, ky) = &s.knots[self.stage]; let rim = (s.half.0.min(s.half.1) * 0.1).min(5.0); let mid = |k: &Vec<f64>, o: f64| k.windows(2).map(|w| (w[0] + w[1]) / 2.0 - o).collect::<Vec<_>>(); let (px, py) = (mid(kx, s.ox), mid(ky, s.oy));
        let mask = px.iter().flat_map(|&x| py.iter().map(move |&y| (s.sheet.sdf(x, y) > -rim) as i32)).collect();
        // Flesh flows around a bullet. Touching late keeps it from being pushed aside a cell too early, which would add drag.
        let mut fill = vec![0.75f32; s.grp.len()]; for l in &self.slabs { if let Some(v) = s.mats[l.m].opt("fill") { for &(x, y) in &l.cols { let f = l.fld[self.lat.at(x as usize, y as usize)] as usize; fill[f] = fill[f].max(v as f32) } } }
        // fields of one material, or of materials that weigh the same: their volume follows from mass and pressure. Foam crushes, so it is measured like a mix.
        let mut of = vec![vec![]; s.grp.len()]; for l in &self.slabs { for &(x, y) in &l.cols { let f = l.fld[self.lat.at(x as usize, y as usize)] as usize; if !of[f].contains(&l.m) { of[f].push(l.m) } } }
        let unit = self.stuff().iter().map(|m| m.iter().map(|&m| s.mats[m].get("rho")).fold(0.0, f64::max).max(0.01) as f32).collect();
        let hard = |m: &Material| if m.kind() == "ceramic" { m.get("K1") } else { m.get("rho") * m.get("c0").powi(2) }; let stiff = self.stuff().iter().map(|m| m.iter().map(|&m| hard(&s.mats[m])).fold(0.0, f64::max).max(0.01) as f32).collect();
        let (mut rho, mut bulk) = (vec![0f32; of.len()], vec![0f32; of.len()]); for (f, m) in of.iter().enumerate() { if m.is_empty() || m.iter().any(|&m| s.mats[m].kind() == "foam") { continue } let r: Vec<f64> = m.iter().map(|&m| s.mats[m].get("rho")).collect(); let (lo, hi) = r.iter().fold((f64::MAX, 0f64), |a, &r| (a.0.min(r), a.1.max(r))); if hi > 1.06 * lo { continue }
            rho[f] = ((lo + hi) / 2.0) as f32; bulk[f] = m.iter().map(|&m| { let m = &s.mats[m]; if m.kind() == "ceramic" { m.get("K1") } else { m.get("rho") * m.get("c0").powi(2) } }).fold(f64::MAX, f64::min) as f32 }
        self.gpu.grid(&Grid { k: [kx.clone(), ky.clone(), s.kz.clone()], nf: s.grp.len(), dx: s.cfg.dx, sx: if s.symx { 5 } else { -1 }, sy: if s.symy { 5 } else { -1 }, mu: s.cfg.friction, clamp: match s.cfg.edge.as_str() { "free" => 0, "clamped" => 1, _ => 2 },
            cz1: s.back + 2.0 * s.cfg.dx, hf: if s.head.is_some() { s.grp.len() as i32 - 1 } else { 0 }, mask, grp: s.grp.clone(), fill, rho, bulk, unit, stiff })
    }
    pub fn fire(&mut self, k: usize) -> Result<()> { let q = &self.s.shots[k]; self.gpu.fire(q.start, q.start + q.n)?; self.left = 0; self.calls = 0; self.top = 0.0; self.health.low = f64::MAX; self.health.shot = self.steps; Ok(()) }
    /// damp the panel to rest, as it would be when a follow-up shot arrives
    pub fn settle(&mut self, us: f64, zmax: f64) -> Result<()> {
        self.gpu.damp(0.25)?; self.step((us / self.dt) as usize)?; self.gpu.damp(0.0)?; self.gpu.settle(self.s.front - 1.5, zmax)?; self.health.low = f64::MAX; self.gpu.affine()?; self.left = 0; Ok(())
    }
    /// Steps until the next look at where the particles are. Nobody may leave the room kept free around it: one cell, which allows for a particle at rest that is
    /// struck by the bullet, and more for those that are faster already.
    pub fn every(&self) -> f64 { let v0 = self.s.shots.iter().map(|q| q.v).fold(0.0, f64::max); let v = if self.top > 0.0 { (2.0 * self.top).min(1.2 * v0) } else { 1.2 * v0 }; ((0.9 * self.s.cfg.dx / (v.max(1e-3) * self.dt)).clamp(1.0, 24.0).floor().max(self.unit() as f64) / self.unit() as f64).floor() * self.unit() as f64 }
    /// Checks what the graphics card kept an eye on since the last call: every step counts, so trouble shows up within about ten of them.
    fn look(&mut self) -> Result<()> {
        if self.steps == self.health.at { return Ok(()) } let w = self.gpu.watch()?; let sym = self.s.sym(); let v0 = self.s.shots.iter().map(|q| q.v).fold(0.0, f64::max); let h = &mut self.health; h.at = self.steps; if w.moving == 0 && w.work == 0 { return Ok(()) } // nothing added up yet, as right after going on from a saved state
        h.moving = w.moving as f64 / 1.07374e9 * sym; h.used = w.work as f64 / 1.07374e9 * sym; h.top = w.top as f64 * 1e3; h.lost = w.lost as u64; if h.given <= 0.0 { return Ok(()) } let all = h.moving + h.used; if self.steps > h.shot || self.steps == 0 { h.low = h.low.min(all) } // what was added up before a shot does not know its energy yet
        let t = self.t; if self.s.cfg.tries == 0 && std::env::var("BL_TRIP").is_ok_and(|v| v.parse().is_ok_and(|v: f64| t > v)) { say(Level::Warning, format!("Test: started over on purpose at {t:.1} µs")); bail!(Unstable) }
        if all > 1.15 * h.given { say(Level::Warning, format!("Energy is out of balance at {t:.1} µs: {all:.0} J, but the bullets brought {:.0} J", h.given)); bail!(Unstable) }
        if all - h.low > 0.05 * h.given && !h.told.0 { h.told.0 = true; say(Level::Warning, format!("Energy rose by {:.0} J of {:.0} J at {t:.1} µs. Small rises come from springback; the run goes on and stops if it gets worse", all - h.low, h.given)) }
        if h.top > 6e3 * v0 && h.top > 6000.0 && !h.told.1 { h.told.1 = true; say(Level::Warning, format!("A loose piece moves at {:.0} m/s at {t:.1} µs, much faster than the bullet came in", h.top)) } Ok(())
    }
    pub fn step(&mut self, k: usize) -> Result<()> {
        let unit = self.unit(); let k = k.div_ceil(unit) * unit;
        for q in 0..k {
            if self.left <= 0 {
                let t = std::time::Instant::now(); let k = self.every().min(cap()).max(self.unit() as f64); let order = self.calls == 0 || self.calls >= tidy(); if order { self.calls = 0 } let (v, b) = self.gpu.rebin(order, 2.0 * k * self.dt)?; self.left = k as i32; self.blocks = b; self.top = v as f64; if let Some(p) = &mut self.time { self.gpu.sync()?; p[10] += t.elapsed().as_secs_f64() }
                if !v.is_finite() { say(Level::Warning, format!("A particle speed is no longer a number at {:.1} µs", self.t)); bail!(Unstable) } self.look()?;
            }
            self.left -= 1; self.calls += 1; let full = self.left == 0 || q == k - 1;
            for i in 0..gpu::STAGES.len() { let t = std::time::Instant::now(); self.gpu.stage(i, full, q % unit)?; if let Some(p) = &mut self.time { self.gpu.sync()?; p[i] += t.elapsed().as_secs_f64() } }
            self.t += self.dt; self.steps += 1;
        }
        Ok(())
    }
    /// The lattice and layers of the next stage, how the columns split, and which old particle each new one comes from.
    fn geometry(&self, stage: usize) -> Geo {
        let old = &self.lat; let sp = self.s.split(old, stage); let new = Setup::refine(old, &sp); let par = |n: &[usize]| n.iter().enumerate().flat_map(|(i, &k)| std::iter::repeat_n(i, k)).collect::<Vec<_>>(); let (px, py) = (par(&sp.0), par(&sp.1));
        let mut from: Vec<u32> = (0..self.nb as u32).collect(); let mut slabs = vec![];
        for l in &self.slabs {
            let start = from.len(); let mut q = Slab { n: 0, lat: vec![-1; new.len()], cols: vec![], tid: vec![0; new.len()], fld: vec![0; new.len()], ..l.clone() };
            for i in 0..new.gx.len() { for j in 0..new.gy.len() { let o = old.at(px[i], py[j]); if l.lat[o] < 0 { continue } let k = new.at(i, j); q.lat[k] = from.len() as i32; q.tid[k] = l.tid[o]; q.fld[k] = l.fld[o]; q.cols.push((i as u32, j as u32)); from.extend(l.lat[o] as u32..(l.lat[o] as usize + l.nz) as u32) } }
            q.n = from.len() - start; slabs.push(q);
        }
        Geo { sp, new, px, py, from, slabs }
    }
    /// what has to be stored to go on later: every column that is not worked out again, and the glue
    pub fn columns() -> impl Iterator<Item = usize> { (0..col::N).filter(|k| !(col::S0..col::WMAX).contains(k) && *k != col::PID) }
    pub fn glue(&self) -> Result<(Vec<i32>, Vec<f32>, Vec<i32>)> { Ok((self.bond.0.clone(), if self.bond.0.is_empty() { vec![] } else { self.gpu.bond_strength(self.bond.0.len())? }, self.bond.2.clone())) }
    /// Carry on from stored columns. Only right after `new`.
    pub fn restore(&mut self, stage: usize, t: f64, steps: u64, mut c: Vec<Vec<f32>>, bond: (Vec<i32>, Vec<f32>, Vec<i32>), whole: bool) -> Result<()> {
        for q in 1..=stage { let g = self.geometry(q); self.n = g.from.len(); self.lat = g.new; self.slabs = g.slabs; self.stage = q }
        if Self::columns().any(|k| c[k].len() != self.n) { bail!("The saved state does not fit these settings") } c[col::PID] = (0..self.n).map(|i| f32::from_bits(i as u32)).collect();
        for l in &self.slabs[..self.na] { for &(x, y) in &l.cols { let q = self.lat.at(x as usize, y as usize); for i in l.lat[q] as usize..l.lat[q] as usize + l.nz { let v = &mut c[col::INFO][i]; *v = f32::from_bits(v.to_bits() & !0xff00 | (l.fld[q] as u32) << 8) } } } // versions up to 1.2.1 numbered the fields differently
        self.bond = bond; self.t = t; self.steps = steps; self.left = 0; self.calls = 0; self.send_grid()?; self.upload(&c)?; if !whole { self.gpu.press()? }
        let hf = self.s.grp.len() - 1; if self.s.head.is_some() && c[col::INFO].iter().enumerate().any(|(i, q)| (q.to_bits() >> 8 & 255) as usize == hf && (4..7).any(|k| c[k][i] != 0.0)) { self.gpu.awake()? } Ok(())
    }
    /// Move on to a stage: put fine cells around its shots and split the coarse particles there. The panel must be at rest.
    pub fn refine(&mut self, stage: usize) -> Result<()> {
        if stage == self.stage { return Ok(()) }
        let Geo { sp, new, px, py, from, slabs } = self.geometry(stage); let old = std::mem::take(&mut self.lat); self.stage = stage; let nb = self.nb;
        let n = from.len(); let take = |c: usize| self.gpu.take(c, None, self.n); let pos = [take(0)?, take(1)?, take(2)?]; let inf = take(col::INFO)?;
        // children sit on the bent surface: their offset follows the slope between the neighbouring columns
        let mut xyz: Vec<[f32; 3]> = from.par_iter().map(|&i| { let i = i as usize; [pos[0][i], pos[1][i], pos[2][i]] }).collect(); let mut share = vec![1f32; n]; let mut wmax = vec![0f32; n]; let w0 = take(col::WMAX)?; wmax[..nb].copy_from_slice(&w0[..nb]);
        // damage from earlier shots that now sits in coarser cells keeps the strength of the cells it was made in
        let cw = |ax: usize, g: f64| { let (k, o) = if ax == 0 { (&self.s.knots[stage].0, self.s.ox) } else { (&self.s.knots[stage].1, self.s.oy) }; let i = (k.partition_point(|&v| v <= g + o) - 1).min(k.len() - 2); k[i + 1] - k[i] };
        for (l, q) in self.slabs.iter().zip(&slabs) {
            let slope = |i: usize, j: usize, k: usize, ax: usize| -> [f64; 3] {
                let (g, u) = if ax == 0 { (&old.gx, i) } else { (&old.gy, j) }; let me = old.at(i, j); let mut e = [0.0; 3]; e[ax] = 1.0; if u == 0 || u + 1 >= g.len() { return e }
                let (a, b) = if ax == 0 { (old.at(i - 1, j), old.at(i + 1, j)) } else { (old.at(i, j - 1), old.at(i, j + 1)) }; if l.lat[a] < 0 || l.lat[b] < 0 || l.tid[a] != l.tid[me] || l.tid[b] != l.tid[me] { return e }
                let (p, r) = (l.lat[a] as usize + k, l.lat[b] as usize + k); if (inf[p].to_bits() | inf[r].to_bits()) & col::DEAD != 0 { return e } let d = g[u + 1] - g[u - 1]; let s = [0, 1, 2].map(|c| (pos[c][r] - pos[c][p]) as f64 / d); if (0..3).any(|c| (s[c] - e[c]).abs() > 0.5) { e } else { s }
            };
            let part: Vec<(usize, Vec<[f32; 3]>, f32, f32)> = q.cols.par_iter().map(|&(i, j)| { let (i, j) = (i as usize, j as usize); let (a, b) = (px[i], py[j]); let at = q.lat[new.at(i, j)] as usize; let m = sp.0[a] * sp.1[b]; let (du, dv) = (new.gx[i] - old.gx[a], new.gy[j] - old.gy[b]);
                let v = (0..l.nz).map(|k| { let p = xyz[at + k]; if m == 1 { return p } let (s, t) = (slope(a, b, k, 0), slope(a, b, k, 1)); [0, 1, 2].map(|c| p[c] + (du * s[c] + dv * t[c]) as f32) }).collect(); let (own, cell) = (2.04 * new.wx[i].max(new.wy[j]), cw(0, new.gx[i]).max(cw(1, new.gy[j]))); (at, v, 1.0 / m as f32, if own < 0.75 * cell { own as f32 } else { 1e9 }) }).collect();
            for (at, v, m, w) in part { let k = v.len(); xyz[at..at + k].copy_from_slice(&v); share[at..at + k].fill(m); wmax[at..at + k].fill(w) }
        }
        let mut c: Vec<Vec<f32>> = vec![vec![]; col::N]; for k in 0..3 { c[k] = xyz.iter().map(|p| p[k]).collect() }
        for k in 3..col::N { if (8..17).contains(&k) { continue } if k == col::PID { c[k] = (0..n).map(|i| f32::from_bits(i as u32)).collect(); continue } if k == col::WMAX { c[k] = std::mem::take(&mut wmax); continue }
            let a = take(k)?; c[k] = from.par_iter().zip(&share).map(|(&i, &s)| if k == col::VOL || k == col::W { a[i as usize] * s } else { a[i as usize] }).collect() }
        if !self.bond.0.is_empty() {
            let st = self.gpu.bond_strength(self.bond.0.len())?; let mut at = vec![-1i32; self.n]; for (i, &p) in self.bond.0.iter().enumerate() { at[p as usize] = i as i32 } let mut b = (vec![], vec![], vec![]);
            for i in nb..n { let k = at[from[i] as usize]; if k >= 0 { b.0.push(i as i32); b.1.push(st[k as usize]); b.2.push(self.bond.2[k as usize]) } } self.bond = b;
        }
        self.n = n; self.lat = new; self.slabs = slabs; self.send_grid()?; self.upload(&c)?; self.gpu.affine()?; self.left = 0; self.calls = 0; Ok(())
    }
}

/// Energy in joules and the state of the particles, as the solver last saw them
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)] #[serde(default)]
pub struct Health { pub moving: f64, pub used: f64, /// what the bullets fired so far brought in
    pub given: f64, pub top: f64, pub lost: u64, #[serde(skip)] low: f64, #[serde(skip)] at: u64, #[serde(skip)] shot: u64, #[serde(skip)] told: (bool, bool) }
impl Default for Health { fn default() -> Self { Health { moving: 0.0, used: 0.0, given: 0.0, top: 0.0, lost: 0, low: f64::MAX, at: 0, shot: 0, told: (false, false) } } }
#[derive(Debug)] pub struct Unstable;
impl std::fmt::Display for Unstable { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { write!(f, "The simulation went unstable; try a finer grid") } }
impl std::error::Error for Unstable {}
/// steps between two sorts of the particles
fn tidy() -> u32 { std::env::var("BL_ORDER").ok().and_then(|v| v.parse().ok()).unwrap_or(15) }
/// tests only: most steps between two looks at where the particles are
fn cap() -> f64 { std::env::var("BL_CAP").ok().and_then(|v| v.parse().ok()).unwrap_or(1e9) }
