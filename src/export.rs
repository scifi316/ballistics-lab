//! Writes pictures (PNG) and videos (MP4 if ffmpeg is installed, otherwise Motion-JPEG AVI).
use anyhow::{bail, Result};
use std::{fs::File, io::{Seek, SeekFrom, Write}, path::PathBuf, process::{Child, Command, Stdio}};

/// Takes finished pictures, rows from bottom to top with four bytes a pixel, on a thread of its own.
pub enum Sink { Image(PathBuf, [usize; 2]), Ffmpeg(Child), Avi(Avi) }
impl Sink {
    /// picks a free file name in `dir`
    pub fn new(dir: PathBuf, name: &str, video: bool, size: [usize; 2], fps: f64) -> Result<(PathBuf, Sink)> {
        std::fs::create_dir_all(&dir)?; let base: String = name.trim_start_matches('.').chars().map(|c| if c.is_alphanumeric() || "-+.".contains(c) { c } else { '_' }).take(90).collect(); let ff = video && command().arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success()); let ext = if !video { "png" } else if ff { "mp4" } else { "avi" };
        let path = (1..).map(|i| dir.join(if i == 1 { format!("{base}.{ext}") } else { format!("{base}_{i}.{ext}") })).find(|p| !p.exists()).unwrap(); let [w, h] = size;
        let s = if !video { Sink::Image(path.clone(), size) } else if ff { Sink::Ffmpeg(command().args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-r", &format!("{fps}"), "-i", "-", "-vf", "vflip,scale=out_color_matrix=bt709:out_range=tv", "-c:v", "libx264", "-preset", "veryfast", "-crf", "18", "-pix_fmt", "yuv420p", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-movflags", "+faststart"]).arg(&path).stdin(Stdio::piped()).spawn()?) } else { Sink::Avi(Avi::new(&path, w, h, fps)?) }; Ok((path, s))
    }
    pub fn add(&mut self, b: &[u8], times: u32) -> Result<()> {
        let rgb = |[w, h]: [usize; 2]| -> Vec<u8> { b.chunks_exact(4 * w).take(h).rev().flat_map(|r| r.chunks_exact(4).flat_map(|c| [c[0], c[1], c[2]])).collect() };
        match self { Sink::Image(p, s) => image::save_buffer(p, &rgb(*s), s[0] as u32, s[1] as u32, image::ColorType::Rgb8)?, Sink::Ffmpeg(c) => for _ in 0..times { c.stdin.as_mut().unwrap().write_all(b)? }, Sink::Avi(a) => { a.add(&rgb(a.size))?; for _ in 1..times { a.again()? } } } Ok(())
    }
    pub fn finish(self) -> Result<()> { match self { Sink::Image(..) => Ok(()), Sink::Ffmpeg(mut c) => { drop(c.stdin.take()); if !c.wait()?.success() { bail!("The video could not be written") } Ok(()) } Sink::Avi(a) => a.finish() } }
}
fn command() -> Command { #[allow(unused_mut)] let mut c = Command::new("ffmpeg"); #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); } c }

pub struct Avi { f: File, size: [usize; 2], idx: Vec<(u32, u32)>, max: u32, fps: f64 }
impl Avi {
    fn new(p: &PathBuf, w: usize, h: usize, fps: f64) -> Result<Avi> { let mut a = Avi { f: File::create(p)?, size: [w, h], idx: vec![], max: 0, fps }; a.header(0)?; Ok(a) }
    fn header(&mut self, data: u32) -> Result<()> {
        let (w, h, n) = (self.size[0] as u32, self.size[1] as u32, self.idx.len() as u32); let mut b: Vec<u8> = vec![]; let mut u = |v: &[u32]| v.iter().for_each(|x| b.extend(x.to_le_bytes())); let t = |s: &[u8; 4]| u32::from_le_bytes(*s); let rate = (self.fps * 1000.0) as u32;
        u(&[t(b"RIFF"), 4 + 200 + 12 + data + 8 + 16 * n, t(b"AVI "), t(b"LIST"), 192, t(b"hdrl"), t(b"avih"), 56, (1e6 / self.fps) as u32, 0, 0, 0x10, n, 0, 1, self.max, w, h, 0, 0, 0, 0, t(b"LIST"), 116, t(b"strl"), t(b"strh"), 56, t(b"vids"), t(b"MJPG"), 0, 0, 0, 1000, rate, 0, n, self.max, u32::MAX, 0, 0, w | h << 16, t(b"strf"), 40, 40, w, h, 1 | 24 << 16, t(b"MJPG"), w * h * 3, 0, 0, 0, 0, t(b"LIST"), 4 + data, t(b"movi")]); self.f.seek(SeekFrom::Start(0))?; self.f.write_all(&b)?; Ok(())
    }
    fn add(&mut self, rgb: &[u8]) -> Result<()> { let mut j = vec![]; image::codecs::jpeg::JpegEncoder::new_with_quality(&mut j, 85).encode(rgb, self.size[0] as u32, self.size[1] as u32, image::ExtendedColorType::Rgb8)?; let n = j.len() as u32; if n & 1 == 1 { j.push(0) } let at = self.idx.last().map_or(4, |l| l.0 + 8 + (l.1 + 1 & !1)); self.f.write_all(b"00dc")?; self.f.write_all(&n.to_le_bytes())?; self.f.write_all(&j)?; self.idx.push((at, n)); self.max = self.max.max(n); Ok(()) }
    /// shows the picture before once more: an empty entry
    fn again(&mut self) -> Result<()> { let at = self.idx.last().map_or(4, |l| l.0 + 8 + (l.1 + 1 & !1)); self.f.write_all(b"00dc")?; self.f.write_all(&0u32.to_le_bytes())?; self.idx.push((at, 0)); Ok(()) }
    fn finish(mut self) -> Result<()> { let data = self.idx.last().map_or(0, |l| l.0 - 4 + 8 + (l.1 + 1 & !1)); self.f.write_all(b"idx1")?; self.f.write_all(&(16 * self.idx.len() as u32).to_le_bytes())?; for &(a, n) in &self.idx { self.f.write_all(b"00dc")?; for v in [0x10, a, n] { self.f.write_all(&v.to_le_bytes())? } } self.header(data) }
}
