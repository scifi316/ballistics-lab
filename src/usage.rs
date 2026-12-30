//! How busy the computer is: processor, graphics card and memory, read twice a second from Windows and from NVIDIA's driver.
use std::{collections::VecDeque, ffi::{c_char, c_void, CStr}, sync::{Arc, Mutex}, time::Duration};

#[derive(Clone, Default)]
pub struct Usage { /// whole processor, %, and the part of it this program and its calculation take
    pub cpu: f32, pub own: f32, /// bytes of memory: the window, the calculation, in use by everything, installed
    pub window: u64, pub solver: u64, pub used: u64, pub total: u64, pub gpu: Option<Gpu>, /// the last two minutes
    pub cpus: VecDeque<f32>, pub gpus: VecDeque<f32> }
#[derive(Clone, Copy, Default)]
pub struct Gpu { pub busy: f32, pub used: u64, pub total: u64, pub watts: f32, pub limit: f32, pub temp: u32 }
pub const KEEP: usize = 240;

type Handle = *mut c_void;
#[repr(C)] #[derive(Default)] struct Mem { len: u32, load: u32, total: u64, free: u64, rest: [u64; 5] }
#[repr(C)] #[derive(Default)] struct Proc { cb: u32, faults: u32, peak: usize, now: usize, rest: [usize; 6] }
#[link(name = "kernel32")]
extern "system" {
    fn GetSystemTimes(idle: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
    fn GetProcessTimes(h: Handle, made: *mut u64, exit: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
    fn GlobalMemoryStatusEx(m: *mut Mem) -> i32; fn K32GetProcessMemoryInfo(h: Handle, p: *mut Proc, n: u32) -> i32;
    fn GetCurrentProcess() -> Handle; fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle; fn CloseHandle(h: Handle) -> i32;
    fn LoadLibraryA(name: *const c_char) -> Handle; fn GetProcAddress(m: Handle, name: *const c_char) -> *mut c_void;
}
/// memory and processor time of one process
fn process(h: Handle) -> (Proc, u64) { let mut p = Proc { cb: std::mem::size_of::<Proc>() as u32, ..Default::default() }; let (mut a, mut b, mut k, mut u) = (0, 0, 0, 0); unsafe { if K32GetProcessMemoryInfo(h, &mut p, p.cb) == 0 { p = Proc::default() } if GetProcessTimes(h, &mut a, &mut b, &mut k, &mut u) == 0 { k = 0; u = 0 } } (p, k + u) }
/// the most memory this process has held so far
pub fn peak() -> u64 { process(unsafe { GetCurrentProcess() }).0.peak as u64 }

/// NVIDIA's management library, which comes with the driver
struct Nvml { dev: Handle, rates: unsafe extern "C" fn(Handle, *mut [u32; 2]) -> i32, mem: unsafe extern "C" fn(Handle, *mut [u64; 3]) -> i32, power: Option<unsafe extern "C" fn(Handle, *mut u32) -> i32>, cap: Option<unsafe extern "C" fn(Handle, *mut u32) -> i32>, temp: Option<unsafe extern "C" fn(Handle, i32, *mut u32) -> i32> }
impl Nvml {
    /// the card with this name, or the first one
    fn open(name: &str) -> Option<Nvml> { unsafe {
        let lib = LoadLibraryA(c"nvml.dll".as_ptr()); if lib.is_null() { return None } let f = |n: &CStr| { let p = GetProcAddress(lib, n.as_ptr()); (!p.is_null()).then_some(p) };
        let init: unsafe extern "C" fn() -> i32 = std::mem::transmute(f(c"nvmlInit_v2")?); if init() != 0 { return None }
        let count: unsafe extern "C" fn(*mut u32) -> i32 = std::mem::transmute(f(c"nvmlDeviceGetCount_v2")?); let get: unsafe extern "C" fn(u32, *mut Handle) -> i32 = std::mem::transmute(f(c"nvmlDeviceGetHandleByIndex_v2")?); let title: unsafe extern "C" fn(Handle, *mut c_char, u32) -> i32 = std::mem::transmute(f(c"nvmlDeviceGetName")?);
        let mut n = 0; count(&mut n); let mut dev: Handle = std::ptr::null_mut(); for i in 0..n { let mut h: Handle = std::ptr::null_mut(); if get(i, &mut h) != 0 { continue } let mut b = [0 as c_char; 96]; title(h, b.as_mut_ptr(), 96); if dev.is_null() { dev = h } if CStr::from_ptr(b.as_ptr()).to_string_lossy() == name { dev = h; break } } if dev.is_null() { return None }
        Some(Nvml { dev, rates: std::mem::transmute(f(c"nvmlDeviceGetUtilizationRates")?), mem: std::mem::transmute(f(c"nvmlDeviceGetMemoryInfo")?), power: f(c"nvmlDeviceGetPowerUsage").map(|p| std::mem::transmute(p)), cap: f(c"nvmlDeviceGetEnforcedPowerLimit").map(|p| std::mem::transmute(p)), temp: f(c"nvmlDeviceGetTemperature").map(|p| std::mem::transmute(p)) })
    } }
    fn read(&self) -> Option<Gpu> { unsafe {
        let (mut r, mut m, mut p, mut c, mut t) = ([0; 2], [0; 3], 0, 0, 0); if (self.rates)(self.dev, &mut r) != 0 || (self.mem)(self.dev, &mut m) != 0 { return None }
        if let Some(f) = self.power { f(self.dev, &mut p); } if let Some(f) = self.cap { f(self.dev, &mut c); } if let Some(f) = self.temp { f(self.dev, 0, &mut t); } Some(Gpu { busy: r[0] as f32, used: m[2], total: m[0], watts: p as f32 / 1e3, limit: c as f32 / 1e3, temp: t })
    } }
}

/// Keeps `Usage` up to date on its own thread. `child` gives the process that is calculating, if there is one.
pub fn watch(card: String, child: impl Fn() -> Option<u32> + Send + 'static, wake: impl Fn(bool) + Send + 'static) -> Arc<Mutex<Usage>> {
    let out = Arc::new(Mutex::new(Usage::default())); let o = out.clone();
    std::thread::spawn(move || {
        let nv = Nvml::open(&card); let (mut idle, mut all, mut mine) = (0u64, 0u64, 0u64); let mut kid = (0u32, 0u64);
        loop {
            let (mut i, mut k, mut u) = (0, 0, 0); unsafe { GetSystemTimes(&mut i, &mut k, &mut u); } let a = k + u; let (own, t) = process(unsafe { GetCurrentProcess() }); let mut spent = t.saturating_sub(mine); let mut solver = 0; let pid = child();
            if let Some(p) = pid { let h = unsafe { OpenProcess(0x1000, 0, p) }; if !h.is_null() { let (m, t) = process(h); solver = m.now as u64; if kid.0 == p { spent += t.saturating_sub(kid.1) } kid = (p, t); unsafe { CloseHandle(h); } } }
            let d = (a - all).max(1) as f32; let mut m = Mem { len: std::mem::size_of::<Mem>() as u32, ..Default::default() }; unsafe { GlobalMemoryStatusEx(&mut m); } let gpu = nv.as_ref().and_then(Nvml::read);
            if all > 0 { let mut o = o.lock().unwrap(); o.cpu = ((1. - (i - idle) as f32 / d) * 100.).clamp(0., 100.); o.own = (spent as f32 / d * 100.).clamp(0., o.cpu); o.window = own.now as u64; o.solver = solver; o.used = m.total - m.free; o.total = m.total; o.gpu = gpu; let c = o.cpu; o.cpus.push_back(c); if let Some(g) = gpu { o.gpus.push_back(g.busy) } while o.cpus.len() > KEEP { o.cpus.pop_front(); } while o.gpus.len() > KEEP { o.gpus.pop_front(); } }
            (idle, all, mine) = (i, a, t); wake(pid.is_some()); std::thread::sleep(Duration::from_millis(500));
        }
    }); out
}

#[cfg(test)]
mod tests {
    #[test] fn reads() { let u = super::watch("".into(), || Some(std::process::id()), |_| ()); std::thread::sleep(std::time::Duration::from_millis(1400)); let u = u.lock().unwrap().clone(); assert!(u.total > 1 << 30 && u.used < u.total && u.window > 1 << 20 && u.solver > 1 << 20 && u.cpu <= 100. && !u.cpus.is_empty()) }
}
