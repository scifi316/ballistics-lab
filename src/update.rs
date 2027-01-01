//! Updates: asks GitHub for the newest release and tells the person about it. Nothing is downloaded or changed here; the download page opens in the browser.
//! Uses curl, which comes with Windows 10 (1803) and later.
use crate::log::{say, Level};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::{path::{Path, PathBuf}, process::{Command, Stdio}, sync::{Arc, Mutex}, time::Instant};

pub const HERE: &str = env!("CARGO_PKG_VERSION");
const PAGE: &str = "https://github.com/scifi316/ballistics-lab/releases";
const API: &str = "https://api.github.com/repos/scifi316/ballistics-lab/releases/latest";

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)] pub enum Mode { #[default] Ask, Never }
#[derive(Clone, PartialEq, Debug)] pub struct New { pub version: String, pub notes: String }
#[derive(Clone, Debug)] pub enum Phase { Idle, Checking, Newest, Found(New), Failed(String) }
#[derive(Default, Serialize, Deserialize)] #[serde(default)] struct Saved { mode: Mode }

pub struct Updates { file: PathBuf, pub mode: Mode, phase: Arc<Mutex<Phase>>, last: Option<Instant>, wake: eframe::egui::Context }

/// A server on this computer stands in for GitHub in tests. No other address is accepted.
fn test() -> Option<String> { std::env::var("BL_UPDATE").ok().filter(|u| u.starts_with("http://127.0.0.1:")) }
fn parts(v: &str) -> Option<[u32; 3]> { let mut p = v.trim_start_matches('v').split('.').map(|q| q.parse().ok()); let r = [p.next()??, p.next()??, p.next()??]; p.next().is_none().then_some(r) }
fn newer(v: &str, than: &str) -> bool { matches!((parts(v), parts(than)), (Some(a), Some(b)) if a > b) }

/// what the answer from GitHub offers, if it is newer than `than`
fn offer(b: &[u8], than: &str) -> Result<Option<New>> {
    #[derive(Deserialize)] struct Release { tag_name: String, #[serde(default)] body: Option<String>, #[serde(default)] draft: bool, #[serde(default)] prerelease: bool }
    let r: Release = serde_json::from_slice(b).context("GitHub's answer could not be read")?; if r.draft || r.prerelease || !newer(&r.tag_name, than) { return Ok(None) }
    Ok(Some(New { version: r.tag_name.trim_start_matches('v').to_string(), notes: plain(&r.body.unwrap_or_default()) }))
}
/// release notes without the formatting marks and without the part on how to install
fn plain(s: &str) -> String {
    let s = s.replace('\r', ""); let s = s.split("**To start:**").next().unwrap(); let mut o = String::new(); let mut rest = s;
    while let Some(i) = rest.find("](") { let (a, b) = (rest[..i].rfind('['), rest[i..].find(')')); match (a, b) { (Some(a), Some(b)) => { o.push_str(&rest[..a]); o.push_str(&rest[a + 1..i]); rest = &rest[i + b + 1..] } _ => { o.push_str(&rest[..i + 2]); rest = &rest[i + 2..] } } } o.push_str(rest);
    o.replace("**", "").replace('`', "").lines().map(|l| l.strip_prefix("- ").map_or(l.to_string(), |l| format!("•  {l}"))).collect::<Vec<_>>().join("\n").trim().to_string()
}
fn ask() -> Result<Option<New>> {
    let t = test(); let p = if t.is_some() { "=http" } else { "=https" }; let mut c = Command::new(PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32").join("curl.exe")); c.stdin(Stdio::null());
    #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); } // no console window
    c.args(["--disable", "--silent", "--show-error", "--fail", "--location", "--connect-timeout", "15", "--max-time", "30", "--max-filesize", "5000000", "--user-agent", "ballistics-lab", "--proto", p, "--proto-redir", p, "--header", "Accept: application/vnd.github+json", t.as_deref().unwrap_or(API)]);
    let o = c.output()?; if !o.status.success() { let e = String::from_utf8_lossy(&o.stderr); bail!("GitHub could not be reached: {}", e.lines().next().unwrap_or("no reason given").trim_start_matches("curl: ")) } offer(&o.stdout, HERE)
}

impl New { /// where to download it
    pub fn page(&self) -> String { format!("{PAGE}/tag/v{}", self.version) } }
impl Updates {
    pub fn new(root: &Path, wake: eframe::egui::Context) -> Updates {
        let file = root.join("data/update.json"); let s: Saved = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Updates { file, mode: s.mode, phase: Arc::new(Mutex::new(Phase::Idle)), last: None, wake }
    }
    pub fn phase(&self) -> Phase { self.phase.lock().unwrap().clone() }
    pub fn save(&self) { if let Some(d) = self.file.parent() { let _ = std::fs::create_dir_all(d); } let _ = std::fs::write(&self.file, serde_json::to_vec(&Saved { mode: self.mode }).unwrap()); }
    /// built from source: updated with git, not from here
    pub fn source(&self) -> bool { test().is_none() && std::env::current_exe().is_ok_and(|e| e.components().any(|c| c.as_os_str() == "target")) }
    /// Looks for a new version at the start and then twice a day.
    pub fn tick(&mut self) { if self.mode != Mode::Never && !self.source() && self.last.is_none_or(|t| t.elapsed().as_secs() > 12 * 3600) { self.check() } }
    pub fn check(&mut self) {
        self.last = Some(Instant::now()); let was = std::mem::replace(&mut *self.phase.lock().unwrap(), Phase::Checking); let (p, w) = (self.phase.clone(), self.wake.clone());
        std::thread::spawn(move || { let r = match ask() { Ok(Some(n)) => { say(Level::Info, format!("Version {} is available", n.version)); Phase::Found(n) } Ok(None) => Phase::Newest,
            Err(e) => { say(Level::Info, format!("Looking for updates: {e:#}")); if let Phase::Found(_) = was { was } else { Phase::Failed(format!("{e:#}")) } } }; *p.lock().unwrap() = r; w.request_repaint() });
    }
}

#[cfg(test)] mod tests {
    use super::*;
    fn answer(tag: &str) -> Vec<u8> { format!(r#"{{"tag_name":"{tag}","body":"**New**\r\n\r\n- **A:** see [the page](https://x.y/z) `now`\r\n\r\n**To start:** download"}}"#).into_bytes() }
    #[test] fn versions() { assert!(newer("v1.10.0", "1.9.9") && newer("2.0.0", "1.99.99") && !newer("1.3.0", "1.3.0") && !newer("1.2.9", "1.3.0") && !newer("1.4", "1.3.0") && !newer("v1.4.0-beta", "1.3.0")); }
    #[test] fn offers() {
        let g = offer(&answer("v1.4.0"), "1.3.0").unwrap().unwrap(); assert_eq!((g.version.as_str(), g.notes.as_str()), ("1.4.0", "New\n\n•  A: see the page now")); assert_eq!(g.page(), format!("{PAGE}/tag/v1.4.0"));
        assert!(offer(&answer("v1.4.0"), "1.4.0").unwrap().is_none() && offer(&answer("v1.4.0/../x"), "1.3.0").unwrap().is_none()); assert!(offer(b"<html>", "1.3.0").is_err());
    }
}
