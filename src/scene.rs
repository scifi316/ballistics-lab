//! The scene as plain solid bodies, for setting up a simulation before anything is calculated.
//! z = 0 is the front of the armour; drawn positions are (z, y, x), as for the particles, so that +x is to the right for the shooter.
use crate::{model::*, sheet::tile_at};

type P2 = [f64; 2];
/// Vertices of 11 floats: position, normal, colour with alpha, and the shot that moves it (0 = nothing).
#[derive(Clone, Default)]
pub struct Bodies { pub tris: Vec<f32>, pub lines: Vec<f32>, pub shots: Vec<ShotMark>, pub thick: f64, pub panel: f64, pub key: u64, /// extra depth taken by layers spread apart
    pub spread: f64, pub corner: [f32; 3], /// from the front of the armour to the back of the head
    pub deep: f64, pub head: Option<[f32; 3]> }
#[derive(Clone)]
pub struct ShotMark { pub dir: [f32; 3], pub at: [f32; 3], pub text: String }
pub const GAP: f64 = 16.0; // how far back bullets are drawn from where they start

pub struct Input<'a> { pub lib: &'a Library, pub sheet: &'a Sheet, pub layers: &'a [Layer], pub bullets: Vec<Option<(Bullet, f64)>>, pub shots: &'a [Shot], pub edge: &'a str, pub standoff: f64, pub flesh: Option<&'a Head>, pub cut: Option<(bool, f64)>, pub spread: bool }

pub fn outline(s: &Sheet) -> Vec<P2> {
    let (a, b) = s.half(); let arc = |cx: f64, cy: f64, r: f64, t0: f64, n: usize, span: f64| (0..=n).map(move |i| { let t = t0 + span * i as f64 / n as f64; [cx + r * t.cos(), cy + r * t.sin()] }); let q = std::f64::consts::FRAC_PI_2;
    match s.shape.as_str() {
        "circle" => arc(0., 0., a, 0., 95, 4. * q * 95. / 96.).collect(), "hexagon" => (0..6).map(|i| { let t = q / 3. * (1. + 2. * i as f64); [b * t.cos(), b * t.sin()] }).collect(),
        "rounded" if s.r > 0.05 => { let r = s.r.min(a).min(b); [(a - r, b - r, 0.), (r - a, b - r, 1.), (r - a, r - b, 2.), (a - r, r - b, 3.)].iter().flat_map(|c| arc(c.0, c.1, r, c.2 * q, 10, q)).collect() }
        _ => vec![[a, b], [-a, b], [-a, -b], [a, -b]],
    }
}
/// keeps the part of a convex polygon where n·p <= c
fn clip(p: &[P2], n: P2, c: f64) -> Vec<P2> {
    let d = |q: &P2| q[0] * n[0] + q[1] * n[1] - c; let mut o = vec![];
    for i in 0..p.len() { let (a, b) = (p[i], p[(i + 1) % p.len()]); let (u, v) = (d(&a), d(&b)); if u <= 0. { o.push(a) } if (u < 0. && v > 0.) || (u > 0. && v < 0.) { let t = u / (u - v); o.push([a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]) } } o
}
fn clip_to(p: Vec<P2>, by: &[P2]) -> Vec<P2> { let mut p = p; for i in 0..by.len() { if p.is_empty() { break } let (a, b) = (by[i], by[(i + 1) % by.len()]); let n = [b[1] - a[1], a[0] - b[0]]; if n[0].hypot(n[1]) < 1e-9 { continue } p = clip(&p, n, n[0] * a[0] + n[1] * a[1]) } p }

impl Bodies {
    fn v(o: &mut Vec<f32>, p: [f64; 3], n: [f64; 3], c: [f32; 4], g: usize) { o.extend([p[2] as f32, p[1] as f32, p[0] as f32, n[2] as f32, n[1] as f32, n[0] as f32, c[0], c[1], c[2], c[3], g as f32]) }
    fn line(&mut self, a: [f64; 3], b: [f64; 3], c: [f32; 4], g: usize) { for p in [a, b] { Self::v(&mut self.lines, p, [0.; 3], c, g) } }
    fn prism(&mut self, p: &[P2], z0: f64, z1: f64, c: [f32; 3]) {
        if p.len() < 3 { return } let f = [c[0], c[1], c[2], 1.]; let e = [c[0] * 0.35, c[1] * 0.35, c[2] * 0.35, 1.]; let n = p.len(); let at = |i: usize, z: f64| [p[i % n][0], p[i % n][1], z]; let side = |i: usize| { let (a, b) = (p[i % n], p[(i + 1) % n]); let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-12); [(b[1] - a[1]) / l, (a[0] - b[0]) / l, 0.] };
        for (z, k) in [(z0, -1.), (z1, 1.)] { for i in 1..n - 1 { for q in [0, i, i + 1] { Self::v(&mut self.tris, at(q, z), [0., 0., k], f, 0) } } }
        for i in 0..n { let s = side(i); for (q, z) in [(i, z0), (i + 1, z0), (i + 1, z1), (i, z0), (i + 1, z1), (i, z1)] { Self::v(&mut self.tris, at(q, z), s, f, 0) } for z in [z0, z1] { self.line(at(i, z), at(i + 1, z), e, 0) } let t = side(i + n - 1); if s[0] * t[0] + s[1] * t[1] < 0.94 { self.line(at(i, z0), at(i, z1), e, 0) } }
    }
    /// surface of revolution of the bullet, nose first along `ax`, tip at `tip`
    fn bullet(&mut self, b: &Bullet, l: f64, tip: [f64; 3], ax: [f64; 3], col: &dyn Fn(usize) -> [f32; 3], g: usize) {
        let u = { let t = if ax[1].abs() < 0.9 { [0., 1., 0.] } else { [1., 0., 0.] }; let c = [ax[1] * t[2] - ax[2] * t[1], ax[2] * t[0] - ax[0] * t[2], ax[0] * t[1] - ax[1] * t[0]]; let k = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt(); c.map(|v| v / k) }; let w = [ax[1] * u[2] - ax[2] * u[1], ax[2] * u[0] - ax[0] * u[2], ax[0] * u[1] - ax[1] * u[0]];
        let m = 44; let p = |s: f64, r: f64, k: usize| { let t = k as f64 / m as f64 * std::f64::consts::TAU; [0, 1, 2].map(|i| tip[i] - ax[i] * s + r * (u[i] * t.cos() + w[i] * t.sin())) };
        let hole = |s: f64| if b.cav_d > 0. && b.cav_depth > 0. { b.cav_d / 2. * (1. - s / b.cav_depth).clamp(0., 1.).powf(0.6) } else { 0. };
        // profile from the bottom of the cavity, over the rim, along the outside, to the base
        let mut pr: Vec<(f64, f64)> = vec![]; if b.cav_d > 0. && b.cav_depth > 0. { for i in (0..=14).rev() { let s = b.cav_depth * (i as f64 / 14.); pr.push((s, hole(s).min(b.radius(s, l)))) } } else { pr.push((0., 0.)) }
        let n = 60; for i in 0..=n { let s = l * (i as f64 / n as f64).powf(1.5); pr.push((s, b.radius(s.max(1e-6), l))) } pr.push((l, 0.)); let inside = if b.cav_d > 0. && b.cav_depth > 0. { 15 } else { 1 };
        for i in 0..pr.len() - 1 { let ((s0, r0), (s1, r1)) = (pr[i], pr[i + 1]); let (ds, dr) = (s1 - s0, r1 - r0); let h = ds.hypot(dr); if h < 1e-6 { continue }
            let (sm, rm) = ((s0 + s1) / 2., (r0 + r1) / 2.); let probe = if i + 1 < inside { b.region(sm, rm + 0.15, l) } else if i + 2 >= pr.len() { 0 } else { b.region(sm.max(0.02), (rm - 0.06).max(0.), l) }; let probe = if probe == 0 { if i + 2 >= pr.len() && !b.base_jacket { 1 } else { b.region((sm + 0.2).min(l * 0.98), rm * 0.97, l).max(1) } } else { probe }; let c = col(probe); let f = [c[0], c[1], c[2], 1.];
            for k in 0..m { let nn = |k: usize| { let t = k as f64 / m as f64 * std::f64::consts::TAU; [0, 1, 2].map(|q| ax[q] * dr / h + (u[q] * t.cos() + w[q] * t.sin()) * ds / h) }; for (s, r, q) in [(s0, r0, k), (s1, r1, k), (s1, r1, k + 1), (s0, r0, k), (s1, r1, k + 1), (s0, r0, k + 1)] { Self::v(&mut self.tris, p(s, r, q), nn(q), f, g) } } }
    }
    pub fn build(q: &Input) -> Bodies {
        let mut o = Bodies { panel: 2. * q.sheet.half().0.max(q.sheet.half().1), ..Default::default() }; let out = outline(q.sheet); let (a, b) = q.sheet.half(); let dim = [0.45, 0.5, 0.56, 1.]; let half = |p: Vec<P2>| match q.cut { Some((top, c)) => clip(&p, if top { [1., 0.] } else { [0., 1.] }, c), None => p };
        let mut z = 0.; for (i, l) in q.layers.iter().enumerate() {
            z += l.gap; if q.spread && i > 0 { z += 12.; o.spread += 12. } let c = q.lib.mat(&l.mat).map_or([0.5; 3], |m| m.rgb());
            match l.tiled() { None => o.prism(&half(out.clone()), z, z + l.t, c),
                Some(t) => { let p = t.size + t.gap; let (h, s3) = (t.size / 2., 3f64.sqrt()); let hex = t.pattern == "hex"; let row = if hex { p * s3 / 2. } else { p }; let (ni, nj) = (((a + t.dx.abs()) / p) as i64 + 2, ((b + t.dy.abs()) / row) as i64 + 2);
                    for j in -nj..=nj { for i in -ni..=ni { let odd = j.rem_euclid(2) as f64; let (cx, cy) = (t.dx + i as f64 * p + if hex || t.pattern == "brick" { odd * p / 2. } else { 0. }, t.dy + j as f64 * row);
                        let sq = if hex { (0..6).map(|k| { let g = std::f64::consts::PI / 6. * (1. + 2. * k as f64); [cx + t.size / s3 * g.cos(), cy + t.size / s3 * g.sin()] }).collect() } else { vec![[cx + h, cy + h], [cx - h, cy + h], [cx - h, cy - h], [cx + h, cy - h]] }; debug_assert!(tile_at(Some(t), cx, cy).0 < 0.); o.prism(&half(clip_to(sq, &out)), z, z + l.t, c) } } } }
            z += l.t;
        }
        o.thick = z - o.spread; o.corner = [z as f32 / 2., -b as f32, 0.];
        if q.layers.is_empty() { for i in 0..out.len() { let (p, r) = (out[i], out[(i + 1) % out.len()]); o.line([p[0], p[1], 0.], [r[0], r[1], 0.], dim, 0) } }
        else if q.edge != "free" { // the frame the sheet rests on or is clamped by
            let rim = (a.min(b) * 0.1).min(5.); let (sx, sy) = ((a - rim) / a, (b - rim) / b); let c = [0.27, 0.31, 0.36]; for i in 0..out.len() { let (p, r) = (out[i], out[(i + 1) % out.len()]); if (p[0] - r[0]).hypot(p[1] - r[1]) < 1e-9 { continue } let s = half(vec![p, r, [r[0] * sx, r[1] * sy], [p[0] * sx, p[1] * sy]]); o.prism(&s, z + 0.05, z + 5., c); if q.edge == "clamped" { o.prism(&s, -5., -0.05, c) } } }
        o.deep = o.thick; if let Some(f) = q.flesh.filter(|_| !q.layers.is_empty() && !q.spread) { // a block of skin and flesh, as far around the shots as it is calculated
            let h = z + q.standoff; let mut r = [f64::MAX, f64::MIN, f64::MAX, f64::MIN]; for s in q.shots { let (t, p) = (s.angle.to_radians().tan(), s.dir.to_radians()); for d in [h, h + f.depth] { let (x, y) = (s.x + d * t * p.cos(), s.y + d * t * p.sin()); r = [r[0].min(x), r[1].max(x), r[2].min(y), r[3].max(y)] } }
            let b = half(clip_to(vec![[r[1] + 50., r[3] + 50.], [r[0] - 50., r[3] + 50.], [r[0] - 50., r[2] - 50.], [r[1] + 50., r[2] - 50.]], &out)); let c = |k: &str| q.lib.mat(k).map_or([0.8, 0.6, 0.5], |m| m.rgb()); o.prism(&b, h, h + f.skin, c(&f.skin_mat)); o.prism(&b, h + f.skin, h + f.depth, c(&f.flesh_mat)); o.deep = h + f.depth; o.head = Some([h as f32, b.iter().map(|p| p[1]).fold(f64::MIN, f64::max) as f32, 0.]) }
        if q.standoff > 0. && !q.layers.is_empty() && !q.spread { let h = z + q.standoff; let c = [0.94, 0.71, 0.29, 1.]; if q.flesh.is_none() { for i in 0..out.len() { let (p, r) = (out[i], out[(i + 1) % out.len()]); o.line([p[0], p[1], h], [r[0], r[1], h], c, 0) } let (k, m) = (a * 0.12, b * 0.12); o.line([-k, 0., h], [k, 0., h], c, 0); o.line([0., -m, h], [0., m, h], c, 0); } if o.head.is_none() { o.head = Some([h as f32, b as f32, 0.]) } }
        for (i, s) in q.shots.iter().enumerate() {
            let (th, ph, yw) = (s.angle.to_radians(), s.dir.to_radians(), s.yaw.to_radians()); let dir = |t: f64| [t.sin() * ph.cos(), t.sin() * ph.sin(), t.cos()]; let (d, ax) = (dir(th), dir(th + yw)); let c = SHOT[i.min(2)]; let c = [c[0], c[1], c[2], 1.]; let hit = [s.x, s.y, 0.]; let mut text = format!("{}", i + 1); let mut reach = 6.; let mut r = 4.5;
            if let Some((b, l)) = q.bullets.get(i).and_then(|b| b.as_ref()) {
                r = b.d / 2.; let ez = (1. - ax[2] * ax[2]).max(0.).sqrt() * r + ax[2].abs() * l / 2.; let t = ez / d[2]; let mid = [0, 1, 2].map(|k| hit[k] - d[k] * t); let tip = [0, 1, 2].map(|k| mid[k] + ax[k] * l / 2.); reach = t + l / 2.;
                let mc = |k: &str| q.lib.mat(k).map_or([0.5; 3], |m| m.rgb()); let pal = [[0.5; 3], mc(&b.core), mc(&b.jacket), mc(if b.pen.is_empty() { &b.core } else { &b.pen })]; o.bullet(b, *l, tip, ax, &|k| pal[k], i + 1); text = format!("{}   {}, {:.0} m/s{}", i + 1, b.name, s.v.unwrap_or(0.), if s.angle > 0. { format!(", {:.0}°", s.angle) } else { String::new() });
            }
            let far = reach + GAP + 22.; let (e, m) = (40, far); for k in 0..e { if k % 2 == 0 { let g = |t: f64| [0, 1, 2].map(|q| hit[q] - d[q] * t); o.line(g(m * k as f64 / e as f64), g(m * (k + 1) as f64 / e as f64), c, 0) } } // the flight path, dashed
            for k in 0..48 { let g = |k: usize| { let t = k as f64 / 48. * std::f64::consts::TAU; [s.x + r * 1.25 * t.cos(), s.y + r * 1.25 * t.sin(), -0.12] }; o.line(g(k), g(k + 1), c, 0) }
            o.shots.push(ShotMark { dir: [d[2] as f32, d[1] as f32, d[0] as f32], at: { let t = reach + GAP; [(-d[2] * t) as f32, (s.y - d[1] * t + r + 7.) as f32, (s.x - d[0] * t) as f32] }, text });
        }
        o
    }
}
pub const SHOT: [[f32; 3]; 3] = [[0.353, 0.69, 1.], [0.941, 0.71, 0.29], [0.835, 0.549, 1.]];
