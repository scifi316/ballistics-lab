//! Saves what the middle of the window shows, as a PNG or as a video (MP4 if ffmpeg is installed, otherwise Motion-JPEG AVI).
use anyhow::{bail, Result};
use egui::ColorImage;
use std::{fs::File, io::{Seek, SeekFrom, Write}, path::PathBuf, process::{Child, Command, Stdio}};

enum Sink { Image, Ffmpeg(Child, [usize; 2]), Avi(Avi), Unset }
pub struct Export { pub path: PathBuf, plan: Vec<(usize, u32)>, done: usize, fps: f64, sink: Sink, wait: u8, asked: bool }
impl Export {
    pub fn new(dir: PathBuf, name: &str, video: bool, plan: Vec<(usize, u32)>) -> Result<Export> {
        std::fs::create_dir_all(&dir)?; let base: String = name.trim_start_matches('.').chars().map(|c| if c.is_alphanumeric() || "-+.".contains(c) { c } else { '_' }).take(90).collect(); let ff = video && command().arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success()); let ext = if !video { "png" } else if ff { "mp4" } else { "avi" };
        let path = (1..).map(|i| dir.join(if i == 1 { format!("{base}.{ext}") } else { format!("{base}_{i}.{ext}") })).find(|p| !p.exists()).unwrap(); Ok(Export { path, plan, done: 0, fps: 30.0, sink: if video { Sink::Unset } else { Sink::Image }, wait: 2, asked: false })
    }
    /// true when the window has had time to draw the frame and a picture should be taken
    pub fn ask(&mut self) -> bool { if self.asked { return false } if self.wait > 0 { self.wait -= 1; return false } self.asked = true; true }
    /// takes one picture; returns the next frame to show, or None when finished
    pub fn frame(&mut self, m: &ColorImage) -> Result<Option<usize>> {
        let [w, h] = m.size; let (w2, h2) = (w & !1, h & !1); let mut b = Vec::with_capacity(w2 * h2 * 3); for y in 0..h2 { for x in 0..w2 { let c = m.pixels[y * w + x]; b.extend([c.r(), c.g(), c.b()]) } }
        if let Sink::Unset = self.sink { self.sink = if self.path.extension().is_some_and(|e| e == "mp4") { Sink::Ffmpeg(command().args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", &format!("{w2}x{h2}"), "-r", &format!("{}", self.fps), "-i", "-", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "18"]).arg(&self.path).stdin(Stdio::piped()).spawn()?, [w2, h2]) } else { Sink::Avi(Avi::new(&self.path, w2, h2, self.fps)?) } }
        match &mut self.sink { Sink::Image => { image::save_buffer(&self.path, &b, w2 as u32, h2 as u32, image::ColorType::Rgb8)?; return Ok(None) } Sink::Ffmpeg(c, s) => { if *s != [w2, h2] { bail!("The window changed size while the video was being saved") } for _ in 0..self.plan[self.done].1 { c.stdin.as_mut().unwrap().write_all(&b)? } } Sink::Avi(a) => { if a.size != [w2, h2] { bail!("The window changed size while the video was being saved") } for _ in 0..self.plan[self.done].1 { a.add(&b)? } } Sink::Unset => {} }
        self.asked = false; self.wait = 1; self.done += 1; if let Some(p) = self.plan.get(self.done) { return Ok(Some(p.0)) } match std::mem::replace(&mut self.sink, Sink::Unset) { Sink::Ffmpeg(mut c, _) => { drop(c.stdin.take()); if !c.wait()?.success() { bail!("The video could not be written") } } Sink::Avi(a) => a.finish()?, _ => {} } Ok(None)
    }
}
fn command() -> Command { #[allow(unused_mut)] let mut c = Command::new("ffmpeg"); #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); } c }

struct Avi { f: File, size: [usize; 2], idx: Vec<(u32, u32)>, max: u32, fps: f64 }
impl Avi {
    fn new(p: &PathBuf, w: usize, h: usize, fps: f64) -> Result<Avi> { let mut a = Avi { f: File::create(p)?, size: [w, h], idx: vec![], max: 0, fps }; a.header(0)?; Ok(a) }
    fn header(&mut self, data: u32) -> Result<()> {
        let (w, h, n) = (self.size[0] as u32, self.size[1] as u32, self.idx.len() as u32); let mut b: Vec<u8> = vec![]; let mut u = |v: &[u32]| v.iter().for_each(|x| b.extend(x.to_le_bytes())); let t = |s: &[u8; 4]| u32::from_le_bytes(*s); let rate = (self.fps * 1000.0) as u32;
        u(&[t(b"RIFF"), 4 + 200 + 12 + data + 8 + 16 * n, t(b"AVI "), t(b"LIST"), 192, t(b"hdrl"), t(b"avih"), 56, (1e6 / self.fps) as u32, 0, 0, 0x10, n, 0, 1, self.max, w, h, 0, 0, 0, 0, t(b"LIST"), 116, t(b"strl"), t(b"strh"), 56, t(b"vids"), t(b"MJPG"), 0, 0, 0, 1000, rate, 0, n, self.max, u32::MAX, 0, 0, w | h << 16, t(b"strf"), 40, 40, w, h, 1 | 24 << 16, t(b"MJPG"), w * h * 3, 0, 0, 0, 0, t(b"LIST"), 4 + data, t(b"movi")]); self.f.seek(SeekFrom::Start(0))?; self.f.write_all(&b)?; Ok(())
    }
    fn add(&mut self, rgb: &[u8]) -> Result<()> { let mut j = vec![]; image::codecs::jpeg::JpegEncoder::new_with_quality(&mut j, 92).encode(rgb, self.size[0] as u32, self.size[1] as u32, image::ExtendedColorType::Rgb8)?; let n = j.len() as u32; if n & 1 == 1 { j.push(0) } let at = self.idx.last().map_or(4, |l| l.0 + 8 + (l.1 + 1 & !1)); self.f.write_all(b"00dc")?; self.f.write_all(&n.to_le_bytes())?; self.f.write_all(&j)?; self.idx.push((at, n)); self.max = self.max.max(n); Ok(()) }
    fn finish(mut self) -> Result<()> { let data = self.idx.last().map_or(0, |l| l.0 - 4 + 8 + (l.1 + 1 & !1)); self.f.write_all(b"idx1")?; self.f.write_all(&(16 * self.idx.len() as u32).to_le_bytes())?; for &(a, n) in &self.idx { self.f.write_all(b"00dc")?; for v in [0x10, a, n] { self.f.write_all(&v.to_le_bytes())? } } self.header(data) }
}
