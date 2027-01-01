//! Thin layer over the CUDA solver in cuda/solver.cu
use anyhow::{anyhow, Result};
use std::ffi::{c_char, c_int, c_void, CStr};

pub mod col {
    pub const X: usize = 0; pub const J: usize = 3; pub const VX: usize = 4; pub const VOL: usize = 7; pub const B0: usize = 17; pub const A10: usize = 23; pub const A20: usize = 26; pub const T: usize = 31;
    pub const AUX: usize = 33; pub const W: usize = 34; pub const WMAX: usize = 45; pub const INFO: usize = 46; pub const PID: usize = 47; pub const N: usize = 48;
    pub const DEAD: u32 = 1 << 16; pub const WAIT: u32 = 1 << 17; pub const FAIL: u32 = 1 << 18; pub const S0: usize = 39;
}

#[repr(C)] #[derive(Clone, Copy, Default, Debug)]
pub struct Mat { pub kind: i32, pub rho: f32, pub g: f32, pub k: f32, pub s: f32, pub gamma: f32, pub a: f32, pub b: f32, pub n: f32, pub c: f32, pub m: f32, pub tm: f32, pub cp: f32, pub d: [f32; 5], pub spall: f32, pub ef: f32, pub efs: f32, pub zt: f32, pub xc: f32,
    pub k2: f32, pub k3: f32, pub jm: f32, pub jn: f32, pub jt: f32, pub hel: f32, pub phel: f32, pub plateau: f32, pub lock: f32, pub ks: f32, pub xt: f32, pub ti: f32, pub gic: f32, pub efn: f32, pub asb: f32 }
impl Mat {
    pub fn new(d: &crate::model::Material) -> Mat {
        let g = |k: &str| d.get(k) as f32; let kind = match d.kind() { "metal" => 0, "fibre" => 1, "ceramic" => 2, _ => 3 };
        let mut m = Mat { kind, rho: g("rho"), g: g("G"), cp: (d.get("cp") * 1e-6) as f32, tm: g("Tm"), ..Default::default() };
        if kind == 2 { m.k = g("K1"); m.k2 = g("K2"); m.k3 = g("K3"); m.a = g("jA"); m.b = g("jB"); m.c = g("jC"); m.jm = g("jM"); m.jn = g("jN"); m.jt = g("jT"); m.hel = g("hel"); m.phel = g("phel"); m.d[0] = g("D1"); m.d[1] = g("D2"); return m }
        m.k = (d.get("rho") * d.get("c0").powi(2)) as f32; m.a = g("A") * 1e-3;
        if kind == 3 { m.plateau = g("plateau") * 1e-3; m.lock = g("lock"); m.ks = g("Ks"); return m }
        m.s = g("s"); m.gamma = g("gamma");
        if kind == 1 { m.ef = g("Ef"); m.efs = g("ef"); m.zt = g("zt") * 1e-3; m.xc = g("xc") * 1e-3; m.xt = g("xt") * 1e-3; m.efn = d.opt("efn").unwrap_or(0.5) as f32; m.gic = g("gic") * 1e-6; m.ti = d.opt("ti").unwrap_or(d.get("A")) as f32 * 1e-3; return m }
        m.b = g("B") * 1e-3; m.n = g("n"); m.c = g("C"); m.m = g("m"); m.asb = g("asb"); m.spall = g("spall"); for (i, k) in ["D1", "D2", "D3", "D4", "D5"].iter().enumerate() { m.d[i] = g(k) }
        m
    }
}
#[repr(C)]
struct GridIn { nx: c_int, ny: c_int, nz: c_int, nf: c_int, dx: f32, inv: f32, sx: c_int, sy: c_int, mu: f32, clamp: c_int, cz1: f32, hf: c_int, k: [*const f32; 3], lut: [*const i32; 3], nlut: [c_int; 3], mask: *const i32, grp: *const i32, fill: *const f32, rho: *const f32, bulk: *const f32, unit: *const f32, stiff: *const f32 }
pub struct Grid { pub k: [Vec<f64>; 3], pub nf: usize, pub dx: f64, pub sx: i32, pub sy: i32, pub mu: f64, pub clamp: i32, pub cz1: f64, pub hf: i32, pub mask: Vec<i32>, pub grp: Vec<i32>, pub fill: Vec<f32>, pub rho: Vec<f32>, pub bulk: Vec<f32>, pub unit: Vec<f32>, pub stiff: Vec<f32> }
/// What the solver keeps an eye on: energy used up and moving (in 2^-30 J), particles that left the grid, top speed in km/s
#[repr(C)] #[derive(Default, Clone, Copy)] pub struct Watch { pub work: i64, pub moving: i64, pub lost: i64, pub top: f32 }
#[repr(C)] pub struct Pack { pub ext: [f32; 3], pub vtop: f32 }

extern "C" {
    fn bl_error() -> *const c_char; fn bl_held() -> usize;
    fn bl_device(name: *mut c_char, cap: c_int, free: *mut usize, total: *mut usize) -> c_int;
    fn bl_new() -> *mut c_void; fn bl_free(s: *mut c_void); fn bl_sync() -> c_int;
    fn bl_mats(s: *mut c_void, m: *const Mat, n: c_int) -> c_int;
    fn bl_particles(s: *mut c_void, n: c_int, cols: *const *const f32, dt: f32) -> c_int;
    fn bl_grid(s: *mut c_void, g: *const GridIn) -> c_int;
    fn bl_bonds(s: *mut c_void, n: c_int, idx: *const i32, st: *const f32, pair: *const i32) -> c_int;
    fn bl_bond_strength(s: *mut c_void, out: *mut f32) -> c_int;
    fn bl_affine(s: *mut c_void) -> c_int; fn bl_press(s: *mut c_void) -> c_int; fn bl_damp(s: *mut c_void, d: f32) -> c_int; fn bl_dt(s: *mut c_void, d: f32, rate: *const c_int, nf: c_int) -> c_int; fn bl_awake(s: *mut c_void) -> c_int;
    fn bl_watch(s: *mut c_void, o: *mut Watch) -> c_int;
    fn bl_rebin(s: *mut c_void, order: c_int, reach: f32, vmax: *mut f32, active: *mut c_int) -> c_int;
    fn bl_stage(s: *mut c_void, stage: c_int, full: c_int, phase: c_int) -> c_int;
    fn bl_fire(s: *mut c_void, a: c_int, b: c_int) -> c_int; fn bl_settle(s: *mut c_void, z0: f32, z1: f32) -> c_int;
    fn bl_sums(s: *mut c_void, out: *mut f64) -> c_int;
    fn bl_take(s: *mut c_void, col: c_int, ids: *const i32, n: c_int, out: *mut f32) -> c_int;
    fn bl_record(s: *mut c_void, ids: *const i32, n: c_int, images: c_int) -> c_int;
    fn bl_frame(s: *mut c_void, k: *const Pack, out: *mut u16, nm: c_int, w: c_int, h: c_int, x0: f32, px: f32, mirror: c_int, xs: f32, scale: f32, xray: *mut u16, ev: *mut *mut c_void) -> c_int;
    fn bl_wait(ev: *mut c_void) -> c_int; fn bl_host(bytes: usize) -> *mut c_void; fn bl_host_free(p: *mut c_void);
}
fn ok(r: c_int) -> Result<()> { if r == 0 { Ok(()) } else { Err(anyhow!("Graphics card: {}", unsafe { CStr::from_ptr(bl_error()) }.to_string_lossy())) } }

/// most graphics memory this process has held for its data
pub fn held() -> u64 { unsafe { bl_held() as u64 } }
/// name, free bytes, total bytes
pub fn device() -> Result<(String, usize, usize)> { let mut b = [0 as c_char; 128]; let (mut f, mut t) = (0, 0); unsafe { ok(bl_device(b.as_mut_ptr(), 128, &mut f, &mut t))?; Ok((CStr::from_ptr(b.as_ptr()).to_string_lossy().into(), f, t)) } }

/// page-locked host memory the card can write to while the CPU does something else
pub struct Pinned { p: *mut u16, pub n: usize }
unsafe impl Send for Pinned {}
impl Pinned {
    pub fn new(n: usize) -> Result<Pinned> { let p = unsafe { bl_host(n.max(1) * 2) } as *mut u16; if p.is_null() { ok(1)? } Ok(Pinned { p, n }) }
    pub fn slice(&self) -> &[u16] { unsafe { std::slice::from_raw_parts(self.p, self.n) } }
}
impl Drop for Pinned { fn drop(&mut self) { unsafe { bl_host_free(self.p as _) } } }
pub struct Event(*mut c_void);
unsafe impl Send for Event {}
impl Event { pub fn wait(self) -> Result<()> { unsafe { ok(bl_wait(self.0)) } } }

pub const STAGES: [&str; 10] = ["clear", "scatter", "mirror", "normalize", "glue", "contact", "edges", "mirror back", "glue break", "update"];
pub struct Gpu(*mut c_void);
impl Gpu {
    pub fn new() -> Gpu { Gpu(unsafe { bl_new() }) }
    pub fn mats(&self, m: &[Mat]) -> Result<()> { if m.len() > 64 { return Err(anyhow!("Too many different materials")) } unsafe { ok(bl_mats(self.0, m.as_ptr(), m.len() as _)) } }
    /// particles in id order; empty columns start at zero
    pub fn particles(&self, n: usize, cols: &[Vec<f32>], dt: f64) -> Result<()> { let p: Vec<*const f32> = cols.iter().map(|c| if c.is_empty() { std::ptr::null() } else { assert_eq!(c.len(), n); c.as_ptr() }).collect(); assert_eq!(p.len(), col::N); unsafe { ok(bl_particles(self.0, n as _, p.as_ptr(), dt as f32)) } }
    pub fn grid(&self, g: &Grid) -> Result<()> {
        let inv = 1.0 / (0.98 * g.dx); let k: Vec<Vec<f32>> = g.k.iter().map(|k| k.iter().map(|&x| x as f32).collect()).collect();
        let lut: Vec<Vec<i32>> = g.k.iter().map(|k| (0..(k[k.len() - 1] * inv) as usize + 3).map(|i| (k.partition_point(|&v| v <= i as f64 / inv) as i32 - 1).clamp(0, k.len() as i32 - 2)).collect()).collect();
        let a = GridIn { nx: k[0].len() as i32 - 1, ny: k[1].len() as i32 - 1, nz: k[2].len() as i32 - 1, nf: g.nf as i32, dx: g.dx as f32, inv: inv as f32, sx: g.sx, sy: g.sy, mu: g.mu as f32, clamp: g.clamp, cz1: g.cz1 as f32, hf: g.hf,
            k: [k[0].as_ptr(), k[1].as_ptr(), k[2].as_ptr()], lut: [lut[0].as_ptr(), lut[1].as_ptr(), lut[2].as_ptr()], nlut: [lut[0].len() as i32, lut[1].len() as i32, lut[2].len() as i32], mask: g.mask.as_ptr(), grp: g.grp.as_ptr(), fill: g.fill.as_ptr(), rho: g.rho.as_ptr(), bulk: g.bulk.as_ptr(), unit: g.unit.as_ptr(), stiff: g.stiff.as_ptr() };
        unsafe { ok(bl_grid(self.0, &a)) }
    }
    pub fn bonds(&self, i: &[i32], s: &[f32], p: &[i32]) -> Result<()> { unsafe { ok(bl_bonds(self.0, i.len() as _, i.as_ptr(), s.as_ptr(), p.as_ptr())) } }
    pub fn bond_strength(&self, n: usize) -> Result<Vec<f32>> { let mut v = vec![0f32; n]; unsafe { ok(bl_bond_strength(self.0, v.as_mut_ptr()))? } Ok(v) }
    pub fn press(&self) -> Result<()> { unsafe { ok(bl_press(self.0)) } }
    pub fn affine(&self) -> Result<()> { unsafe { ok(bl_affine(self.0)) } }
    /// the shortest time step, and how many of them make one step of each field
    pub fn set_dt(&self, d: f64, rate: &[i32]) -> Result<()> { unsafe { ok(bl_dt(self.0, d as f32, rate.as_ptr(), rate.len() as _)) } }
    /// calculate the head from now on, whether anything is near it or not
    pub fn awake(&self) -> Result<()> { unsafe { ok(bl_awake(self.0)) } }
    pub fn damp(&self, d: f64) -> Result<()> { unsafe { ok(bl_damp(self.0, d as f32)) } }
    /// top speed, blocks in use
    pub fn watch(&self) -> Result<Watch> { let mut w = Watch::default(); unsafe { ok(bl_watch(self.0, &mut w))? } Ok(w) }
    pub fn rebin(&self, order: bool, reach: f64) -> Result<(f32, usize)> { let (mut v, mut n) = (0., 0); unsafe { ok(bl_rebin(self.0, order as _, reach as f32, &mut v, &mut n))? } Ok((v, n as usize)) }
    pub fn stage(&self, k: usize, full: bool, phase: usize) -> Result<()> { unsafe { ok(bl_stage(self.0, k as _, full as _, phase as _)) } }
    pub fn fire(&self, a: usize, b: usize) -> Result<()> { unsafe { ok(bl_fire(self.0, a as _, b as _)) } }
    pub fn settle(&self, a: f64, b: f64) -> Result<()> { unsafe { ok(bl_settle(self.0, a as f32, b as f32)) } }
    /// kinetic energy of bullets, armour and head, then work used up in each
    pub fn sums(&self) -> Result<[f64; 6]> { let mut o = [0.0; 6]; unsafe { ok(bl_sums(self.0, o.as_mut_ptr()))? } Ok(o) }
    pub fn take(&self, c: usize, ids: Option<&[i32]>, n: usize) -> Result<Vec<f32>> { let mut v = vec![0f32; n]; unsafe { ok(bl_take(self.0, c as _, ids.map_or(std::ptr::null(), |i| i.as_ptr()), n as _, v.as_mut_ptr()))? } Ok(v) }
    pub fn record(&self, ids: &[i32], images: usize) -> Result<()> { unsafe { ok(bl_record(self.0, ids.as_ptr(), ids.len() as _, images as _)) } }
    #[allow(clippy::too_many_arguments)]
    pub fn frame(&self, k: &Pack, out: &Pinned, nm: usize, w: usize, h: usize, x0: f64, px: f64, mirror: bool, xs: f64, scale: f64, xray: &Pinned) -> Result<Event> { let mut e = std::ptr::null_mut(); unsafe { ok(bl_frame(self.0, k, out.p, nm as _, w as _, h as _, x0 as f32, px as f32, mirror as _, xs as f32, scale as f32, xray.p, &mut e))? } Ok(Event(e)) }
    pub fn sync(&self) -> Result<()> { unsafe { ok(bl_sync()) } }
}
impl Drop for Gpu { fn drop(&mut self) { unsafe { bl_free(self.0) } } }
