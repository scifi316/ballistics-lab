//! Updates: asks GitHub for the newest release, downloads its small update file, checks it and puts it in place of the running program.
//! Runs, settings and examples stay as they are. Uses curl and tar, which come with Windows 10 (1803) and later.
use crate::log::{say, Level};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::{path::{Path, PathBuf}, process::{Command, Stdio}, sync::{Arc, Mutex}, time::{Duration, Instant}};

pub const HERE: &str = env!("CARGO_PKG_VERSION");
const PAGE: &str = "https://github.com/scifi316/ballistics-lab/releases";
const API: &str = "https://api.github.com/repos/scifi316/ballistics-lab/releases/latest";
const FILES: &str = "https://github.com/scifi316/ballistics-lab/releases/download/";
/// name of the folder inside the update file, and of the program in it
const INSIDE: &str = "Ballistics Lab"; const PROGRAM: &str = "Ballistics Lab.exe";
const TEXTS: [&str; 4] = ["README.md", "LICENSE", "CREDITS.md", "THIRD-PARTY.txt"];

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)] pub enum Mode { #[default] Ask, Auto, Never }
#[derive(Clone, PartialEq, Debug, Default)] pub struct New { pub version: String, pub notes: String, url: String, pub size: u64, sha: String }
#[derive(Clone, Debug)] pub enum Phase { Idle, Checking, Newest, Found(New), Loading(New), Ready(New), Failed(String, Option<New>) }
#[derive(Default, Serialize, Deserialize)] #[serde(default)] struct Saved { mode: Mode }

pub struct Updater { dir: PathBuf, root: PathBuf, exe: PathBuf, pub mode: Mode, phase: Arc<Mutex<Phase>>, last: Option<Instant>, wake: eframe::egui::Context, /// install as soon as nothing is being calculated
    pub soon: bool, /// install as soon as the running simulation has been saved
    pub going: bool }

/// A server on this computer stands in for GitHub in tests. No other address is accepted.
fn test() -> Option<String> { std::env::var("BL_UPDATE").ok().filter(|u| u.starts_with("http://127.0.0.1:")) }
fn parts(v: &str) -> Option<[u32; 3]> { let mut p = v.trim_start_matches('v').split('.').map(|q| q.parse().ok()); let r = [p.next()??, p.next()??, p.next()??]; p.next().is_none().then_some(r) }
fn newer(v: &str, than: &str) -> bool { matches!((parts(v), parts(than)), (Some(a), Some(b)) if a > b) }
fn tool(name: &str) -> Command {
    let mut c = Command::new(PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32").join(name)); c.stdin(Stdio::null());
    #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); } c
}
fn curl() -> Command { let mut c = tool("curl.exe"); let p = if test().is_some() { "=http" } else { "=https" }; c.args(["--disable", "--silent", "--show-error", "--fail", "--location", "--connect-timeout", "15", "--user-agent", "ballistics-lab", "--proto", p, "--proto-redir", p]); c }

/// What the answer from GitHub offers, if it is newer than `than`. Without a file that can be checked it is only announced: then `url` is empty.
fn offer(b: &[u8], than: &str, files: &str) -> Result<Option<New>> {
    #[derive(Deserialize)] struct Asset { name: String, size: u64, #[serde(default)] digest: Option<String>, browser_download_url: String }
    #[derive(Deserialize)] struct Release { tag_name: String, #[serde(default)] body: Option<String>, #[serde(default)] draft: bool, #[serde(default)] prerelease: bool, #[serde(default)] assets: Vec<Asset> }
    let r: Release = serde_json::from_slice(b).context("GitHub's answer could not be read")?; if r.draft || r.prerelease || !newer(&r.tag_name, than) { return Ok(None) }
    let version = r.tag_name.trim_start_matches('v').to_string(); let want = format!("Ballistics-Lab-{version}-update.zip");
    let file = r.assets.into_iter().find(|a| a.name == want && a.browser_download_url.starts_with(files) && a.size > 0 && a.size <= 500_000_000).and_then(|a| { let sha = a.digest.as_deref()?.strip_prefix("sha256:").filter(|d| d.len() == 64)?.to_lowercase(); Some((a.browser_download_url, a.size, sha)) });
    let (url, size, sha) = file.unwrap_or_default(); Ok(Some(New { version, notes: plain(&r.body.unwrap_or_default()), url, size, sha }))
}
/// release notes without the formatting marks and without the part on how to install
fn plain(s: &str) -> String {
    let s = s.replace('\r', ""); let s = s.split("**To start:**").next().unwrap(); let mut o = String::new(); let mut rest = s;
    while let Some(i) = rest.find("](") { let (a, b) = (rest[..i].rfind('['), rest[i..].find(')')); match (a, b) { (Some(a), Some(b)) => { o.push_str(&rest[..a]); o.push_str(&rest[a + 1..i]); rest = &rest[i + b + 1..] } _ => { o.push_str(&rest[..i + 2]); rest = &rest[i + 2..] } } } o.push_str(rest);
    o.replace("**", "").replace('`', "").lines().map(|l| l.strip_prefix("- ").map_or(l.to_string(), |l| format!("•  {l}"))).collect::<Vec<_>>().join("\n").trim().to_string()
}
fn sha256(b: &[u8]) -> Result<String> {
    #[link(name = "bcrypt")] extern "system" { fn BCryptHash(alg: usize, secret: *const u8, ns: u32, data: *const u8, n: u32, out: *mut u8, no: u32) -> i32; }
    let mut h = [0u8; 32]; if unsafe { BCryptHash(0x41, std::ptr::null(), 0, b.as_ptr(), b.len() as u32, h.as_mut_ptr(), 32) } != 0 { bail!("The checksum could not be worked out") } Ok(h.iter().map(|b| format!("{b:02x}")).collect())
}
fn said(o: &std::process::Output) -> String { let t = String::from_utf8_lossy(&o.stderr); t.lines().next().unwrap_or("no reason given").trim_start_matches("curl: ").to_string() }

fn ask() -> Result<Option<New>> {
    let t = test(); let o = curl().args(["--max-time", "30", "--max-filesize", "5000000", "--header", "Accept: application/vnd.github+json", t.as_deref().unwrap_or(API)]).output()?; if !o.status.success() { bail!("GitHub could not be reached: {}", said(&o)) }
    offer(&o.stdout, HERE, &t.map_or(FILES.to_string(), |t| t[..t.rfind('/').unwrap() + 1].to_string()))
}
/// downloads, checks and unpacks; the new program must start and give the right version
fn fetch(dir: &Path, n: &New) -> Result<()> {
    std::fs::create_dir_all(dir)?; let (zip, new) = (dir.join("update.zip"), dir.join("new")); let _ = std::fs::remove_file(&zip); if new.exists() { std::fs::remove_dir_all(&new)? }
    let o = curl().current_dir(dir).args(["--retry", "3", "--retry-delay", "2", "--speed-limit", "1000", "--speed-time", "60", "--output", "update.zip", &n.url]).output()?; if !o.status.success() { let _ = std::fs::remove_file(&zip); bail!("The download failed: {}", said(&o)) }
    let b = std::fs::read(&zip)?; if b.len() as u64 != n.size || sha256(&b)? != n.sha { let _ = std::fs::remove_file(&zip); bail!("The download is damaged and was deleted") } drop(b);
    std::fs::create_dir_all(&new)?; let o = tool("tar.exe").current_dir(dir).args(["-xf", "update.zip", "-C", "new"]).output()?; if !o.status.success() { bail!("The update could not be unpacked: {}", said(&o)) } let _ = std::fs::remove_file(&zip);
    let p = new.join(INSIDE).join(PROGRAM); let mut c = Command::new(&p); c.arg("version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()); let mut c = c.spawn().context("The new version does not start on this computer")?;
    let t = Instant::now(); while c.try_wait()?.is_none() { if t.elapsed().as_secs() > 30 { let _ = c.kill(); bail!("The new version does not start on this computer") } std::thread::sleep(Duration::from_millis(50)) }
    let v = String::from_utf8_lossy(&c.wait_with_output()?.stdout).trim().to_string(); if v != n.version { bail!("The new version does not start on this computer") } Ok(())
}
/// Puts the new program in the place of the running one. Windows lets a running program be renamed, not overwritten. If anything fails, the old one goes back.
fn swap(dir: &Path, root: &Path, exe: &Path) -> Result<()> {
    let new = dir.join("new").join(INSIDE); let mut old = dir.join("previous.exe"); if old.exists() && std::fs::remove_file(&old).is_err() { old = dir.join(format!("previous-{}.exe", std::process::id())) } // still running somewhere
    if !new.join(PROGRAM).exists() { bail!("The update is no longer there") } std::fs::rename(exe, &old).context("The program file could not be replaced. Is its folder write-protected?")?;
    if let Err(e) = std::fs::rename(new.join(PROGRAM), exe) { std::fs::rename(&old, exe).context("The old program is now in data\\update\\previous.exe")?; return Err(e).context("The program file could not be replaced") }
    if !root.join("Cargo.toml").exists() { for t in TEXTS { let _ = std::fs::copy(new.join(t), root.join(t)); } } let _ = std::fs::remove_dir_all(dir.join("new")); Ok(())
}

impl New {
    /// where to download it by hand
    pub fn page(&self) -> String { format!("{PAGE}/tag/v{}", self.version) }
    /// it has a file that the app can download, check and put in place
    pub fn direct(&self) -> bool { !self.url.is_empty() }
}
impl Updater {
    pub fn new(root: &Path, wake: eframe::egui::Context) -> Updater {
        let dir = root.join("data/update"); let s: Saved = std::fs::read(root.join("data/update.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Updater { dir, root: root.into(), exe: std::env::current_exe().unwrap_or_default(), mode: s.mode, phase: Arc::new(Mutex::new(Phase::Idle)), last: None, wake, soon: false, going: false }
    }
    pub fn phase(&self) -> Phase { self.phase.lock().unwrap().clone() }
    /// the version that can be had
    pub fn news(&self) -> Option<New> { match self.phase() { Phase::Found(n) | Phase::Loading(n) | Phase::Ready(n) | Phase::Failed(_, Some(n)) => Some(n), _ => None } }
    pub fn save(&self) { let _ = std::fs::create_dir_all(self.root.join("data")); let _ = std::fs::write(self.root.join("data/update.json"), serde_json::to_vec(&Saved { mode: self.mode }).unwrap()); }
    /// built from source: updated with git, not from here
    pub fn source(&self) -> bool { test().is_none() && self.exe.components().any(|c| c.as_os_str() == "target") }
    /// Looks for a new version at the start and then twice a day.
    pub fn tick(&mut self) {
        if self.mode != Mode::Never && !self.source() && self.last.is_none_or(|t| t.elapsed().as_secs() > 12 * 3600) && !matches!(self.phase(), Phase::Loading(_) | Phase::Ready(_)) { self.check() }
        if self.mode == Mode::Auto { if let Phase::Found(n) = self.phase() { if n.direct() { self.load(n) } } }
    }
    pub fn check(&mut self) {
        self.last = Some(Instant::now()); let was = self.news(); *self.phase.lock().unwrap() = Phase::Checking; let (p, w) = (self.phase.clone(), self.wake.clone());
        std::thread::spawn(move || { let r = match ask() { Ok(Some(n)) => { say(Level::Info, format!("Version {} is available", n.version)); Phase::Found(n) } Ok(None) => Phase::Newest, Err(e) => { say(Level::Info, format!("Looking for updates: {e:#}")); was.map_or_else(|| Phase::Failed(format!("{e:#}"), None), Phase::Found) } }; *p.lock().unwrap() = r; w.request_repaint() });
    }
    pub fn load(&mut self, n: New) {
        if !n.direct() { return }
        *self.phase.lock().unwrap() = Phase::Loading(n.clone()); let (p, w, d) = (self.phase.clone(), self.wake.clone(), self.dir.clone());
        std::thread::spawn(move || { let r = match fetch(&d, &n) { Ok(()) => { say(Level::Info, format!("Version {} is downloaded and checked", n.version)); Phase::Ready(n) } Err(e) => { say(Level::Warning, format!("Update to {}: {e:#}", n.version)); Phase::Failed(format!("{e:#}"), Some(n)) } }; *p.lock().unwrap() = r; w.request_repaint() });
    }
    /// share of the download that is there
    pub fn share(&self, n: &New) -> f32 { std::fs::metadata(self.dir.join("update.zip")).map_or(0.0, |m| m.len() as f32 / n.size as f32) }
    /// replaces the program; `start` opens the new one
    pub fn install(&mut self, start: bool) -> Result<()> {
        let Phase::Ready(n) = self.phase() else { bail!("There is no update to install") }; let r = swap(&self.dir, &self.root, &self.exe); (self.going, self.soon) = (false, false);
        if let Err(e) = &r { say(Level::Error, format!("Update to {}: {e:#}", n.version)); *self.phase.lock().unwrap() = Phase::Failed(format!("{e:#}"), Some(n)); return r }
        say(Level::Info, format!("Updated from {HERE} to {}", n.version)); *self.phase.lock().unwrap() = Phase::Newest; if start { Command::new(&self.exe).current_dir(&self.root).spawn().context("The new version is in place, but did not open. Please open it yourself")?; } Ok(())
    }
    /// Notes for the version that opens next: what to go on with.
    pub fn leave(&self, v: &serde_json::Value) -> Result<()> { std::fs::create_dir_all(&self.dir)?; Ok(std::fs::write(self.dir.join("after.json"), serde_json::to_vec(v)?)?) }
    /// the notes the version before left; they are read once
    pub fn found(&self) -> Option<serde_json::Value> { let p = self.dir.join("after.json"); let v = serde_json::from_slice(&std::fs::read(&p).ok()?).ok(); let _ = std::fs::remove_file(p); v }
}

#[cfg(test)] mod tests {
    use super::*;
    fn answer(tag: &str, name: &str, url: &str, digest: &str) -> Vec<u8> { format!(r#"{{"tag_name":"{tag}","body":"**New**\r\n\r\n- **A:** see [the page](https://x.y/z) `now`\r\n\r\n**To start:** download","assets":[{{"name":"other.zip","size":1,"browser_download_url":"x"}},{{"name":"{name}","size":9,"digest":"{digest}","browser_download_url":"{url}"}}]}}"#).into_bytes() }
    #[test] fn versions() { assert!(newer("v1.10.0", "1.9.9") && newer("2.0.0", "1.99.99") && !newer("1.3.0", "1.3.0") && !newer("1.2.9", "1.3.0") && !newer("1.4", "1.3.0") && !newer("v1.4.0-beta", "1.3.0")); }
    #[test] fn offers() {
        let d = format!("sha256:{}", "ab".repeat(32)); let u = format!("{FILES}v1.4.0/Ballistics-Lab-1.4.0-update.zip"); let n = "Ballistics-Lab-1.4.0-update.zip"; let g = offer(&answer("v1.4.0", n, &u, &d), "1.3.0", FILES).unwrap().unwrap(); assert_eq!((g.version.as_str(), g.notes.as_str(), g.size), ("1.4.0", "New\n\n•  A: see the page now", 9));
        assert!(offer(&answer("v1.4.0", n, &u, &d), "1.4.0", FILES).unwrap().is_none()); for (n, u, d) in [(n, "https://example.com/Ballistics-Lab-1.4.0-update.zip", d.as_str()), (n, u.as_str(), ""), ("wrong.zip", u.as_str(), d.as_str())] { let g = offer(&answer("v1.4.0", n, u, d), "1.3.0", FILES).unwrap().unwrap(); assert!(!g.direct() && g.page() == format!("{PAGE}/tag/v1.4.0")) } assert!(g.direct()); assert!(offer(b"<html>", "1.3.0", FILES).is_err());
    }
    #[test] fn checksum() { assert_eq!(sha256(b"abc").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"); }
    #[test] fn swaps_and_goes_back() {
        let d = std::env::temp_dir().join(format!("bl-swap-{}", std::process::id())); let n = d.join("u/new").join(INSIDE); std::fs::create_dir_all(&n).unwrap(); let exe = d.join("My lab.exe"); std::fs::write(&exe, "old").unwrap();
        assert!(swap(&d.join("u"), &d, &exe).is_err()); assert_eq!(std::fs::read(&exe).unwrap(), b"old"); // nothing to install: nothing happens
        std::fs::write(n.join(PROGRAM), "new").unwrap(); std::fs::write(n.join("README.md"), "text").unwrap(); swap(&d.join("u"), &d, &exe).unwrap(); assert_eq!(std::fs::read(&exe).unwrap(), b"new"); assert_eq!(std::fs::read(d.join("u/previous.exe")).unwrap(), b"old"); assert!(d.join("README.md").exists()); std::fs::remove_dir_all(&d).unwrap();
    }
}
