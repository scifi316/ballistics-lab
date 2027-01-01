#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Ballistics Lab: 3D particle simulation of bullets against armor.
mod app; mod checks; mod draw; mod export; mod gpu; mod live; mod log; mod model; mod number; mod pick; mod player; mod record; mod scene; mod sheet; mod sim; mod state; mod store; mod timeline; mod update; mod usage; mod view;
use anyhow::Result;
use std::path::{Path, PathBuf};

/// Folder with `data` and `examples`: where the program is, or the project when it was started from the build folder.
fn root() -> PathBuf {
    let e = std::env::current_exe().unwrap_or_default(); let d = e.parent().unwrap_or(Path::new(".")).to_path_buf();
    let built = d.components().any(|c| c.as_os_str() == "target"); // cargo makes its own `examples` folder there, so the project comes first
    [2, 3].iter().filter_map(|&n| d.ancestors().nth(n)).find(|p| built && p.join("Cargo.toml").exists()).map(Path::to_path_buf).unwrap_or(d)
}

fn run(cfg: &Path, out: &Path) -> Result<()> {
    log::child();
    let c: model::Config = serde_json::from_slice(&std::fs::read(cfg)?)?; let lib = model::Library::load(&root().join("data/materials_user.json")); let halt = || if out.join("cancel").exists() { record::Ask::Stop } else if out.join("pause").exists() { record::Ask::Pause } else { record::Ask::Go }; let resume = std::env::args().any(|a| a == "--resume");
    if let Err(e) = if resume { record::resume(&c, &lib, out, &halt) } else { record::simulate_safe(&c, &lib, Some(out), &halt) } { log::say(log::Level::Error, format!("{e:#}")); std::fs::write(out.join("error.txt"), format!("{e:#}"))?; std::process::exit(1) } Ok(())
}
fn window(snap: Option<app::Snap>) -> Result<()> {
    let size = snap.as_ref().map_or([1600., 980.], |s| s.size); let o = eframe::NativeOptions { viewport: egui::ViewportBuilder::default().with_title("Ballistics Lab").with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).unwrap()).with_inner_size(size).with_min_inner_size([1360., 780.]), depth_buffer: 24, multisampling: 4, ..Default::default() };
    eframe::run_native("Ballistics Lab", o, Box::new(|c| Ok(Box::new(app::App::new(c, root(), snap))))).map_err(|e| anyhow::anyhow!("{e}"))
}
fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect(); let opt = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    match a.first().map(String::as_str) {
        Some("version") => { println!("{}", update::HERE); Ok(()) }
        Some("check") => checks::main(&a[1..]), Some("run") if a.len() >= 3 => run(Path::new(&a[1]), Path::new(&a[2])),
        Some("picture") => { let n = |k: &str, d: f64| opt(k).and_then(|v| v.parse().ok()).unwrap_or(d); window(Some(app::Snap { out: a[1].clone().into(), id: opt("--run"), view: opt("--view").unwrap_or_default(), at: n("--at", 0.5), wait: 45, video: a.contains(&"--video".into()), size: [n("--w", 1600.) as f32, n("--h", 980.) as f32], color: n("--color", 0.) as i32, dialog: opt("--dialog").unwrap_or_default(), press: opt("--press").unwrap_or_default(), load: opt("--load"), script: opt("--script").map(|s| s.split(';').map(|q| q.trim().to_string()).filter(|q| !q.is_empty()).collect()).unwrap_or_default(), hold: 0, file: None })) }
        _ => window(None),
    }
}
