//! The window for updates, and handing over to the new version without losing anything.
use super::*;
use crate::update::{self, Mode, Phase};

impl App {
    /// next to the name at the top: the version, or the way to the new one
    pub(super) fn version(&mut self, ui: &mut Ui) {
        let (t, c) = match self.up.phase() { Phase::Found(n) => (if n.direct() { format!("Update to {}", n.version) } else { format!("Version {} is out", n.version) }, BLUE), Phase::Loading(n) => (format!("Getting {}", n.version), BLUE), Phase::Ready(n) => (format!("{} is ready", n.version), GREEN), Phase::Failed(_, Some(_)) => ("Update failed".into(), AMBER), _ => (update::HERE.to_string(), DIM) };
        let b = Button::new(RichText::new(t).color(c).size(12.5)); if ui.add(if c == DIM { b.frame(false) } else { b.stroke(Stroke::new(1f32, c)) }).on_hover_text("Version and updates").clicked() { self.dialog = Dialog::Update }
    }
    /// what the window for updates shows; false closes it
    pub(super) fn news(&mut self, ui: &mut Ui) -> bool {
        let mut keep = true; ui.set_width(460.); let ph = self.up.phase(); ui.label(format!("This is version {}.", update::HERE));
        if let Some(n) = self.up.news() { ui.label(RichText::new(format!("Version {} is available", n.version)).heading()); ScrollArea::vertical().max_height(300.).show(ui, |ui| { ui.set_width(450.); ui.label(&n.notes) }); ui.add_space(4.); if n.direct() { ui.label(dim("Your runs, settings, materials and examples stay as they are.")); } }
        let live = { let r = self.store.runs.lock().unwrap(); r.iter().any(|r| r.status == "running") }; let hunt = self.store.hunting(); let busy = self.store.busy();
        match ph {
            Phase::Idle | Phase::Checking | Phase::Newest | Phase::Failed(_, None) => { match &ph { Phase::Checking => { ui.label(dim("Looking for a new version")); } Phase::Newest => { ui.label("It is the newest one."); } Phase::Failed(e, _) => { ui.label(RichText::new(e).color(AMBER)); } _ => {} } if self.up.source() { ui.label(dim("Built from source: get new versions with git.")); } else if ui.add_enabled(!matches!(ph, Phase::Checking), Button::new("Look for updates now")).clicked() { self.up.check() } }
            Phase::Found(n) if !n.direct() => { ui.label(dim("This version has no file for updating in place. Download the zip, extract all of it to a new folder, close this app, and copy the data folder from here to the new one.")); ui.horizontal(|ui| { if ui.add(Button::new(RichText::new("Open the download page").color(BG)).fill(BLUE)).on_hover_text(n.page()).clicked() { ui.ctx().open_url(OpenUrl::new_tab(n.page())) } if ui.button("Later").clicked() { keep = false } }); }
            Phase::Found(n) | Phase::Failed(_, Some(n)) => { if let Phase::Failed(e, _) = self.up.phase() { ui.label(RichText::new(e).color(AMBER)); } ui.horizontal(|ui| { if ui.add(Button::new(RichText::new(if matches!(self.up.phase(), Phase::Failed(..)) { "Try again" } else { "Update now" }).color(BG)).fill(BLUE)).on_hover_text(format!("{:.0} MB. Closes and reopens the app by itself", n.size as f64 / 1e6)).clicked() { self.up.load(n.clone()); self.up.soon = !busy; } if ui.button("Later").clicked() { keep = false } ui.hyperlink_to("Open the download page", n.page()); }); }
            Phase::Loading(n) => { let k = self.up.share(&n); ui.add(ProgressBar::new(k).desired_height(8.)); ui.label(dim(if k < 1. { "Downloading" } else { "Checking the download" })); ui.ctx().request_repaint_after_secs(0.1); }
            Phase::Ready(_) if self.up.going => { ui.label(dim("Saving the simulation, then updating")); ui.ctx().request_repaint(); }
            Phase::Ready(_) if self.up.soon => { ui.label(dim(if self.film.is_some() || busy { "The app updates as soon as it is done calculating and saving." } else { "Updating" })); if ui.button("Not now").clicked() { self.up.soon = false } }
            Phase::Ready(_) => { if busy { ui.label(if hunt { "A speed search is running. It cannot be paused, so the update waits for it." } else { "A simulation is being calculated. It can be paused for the update and then goes on by itself." }); }
                ui.horizontal(|ui| { if busy { if !hunt && live && ui.add(Button::new(RichText::new("Pause, update, go on").color(BG)).fill(BLUE)).clicked() { self.hand_over() } if ui.button("Update when it is done").clicked() { self.up.soon = true } } else if ui.add(Button::new(RichText::new("Restart and update").color(BG)).fill(BLUE)).clicked() { self.up.soon = true } if ui.button("Later").clicked() { keep = false } }); }
        }
        ui.separator(); let old = self.up.mode; ui.horizontal(|ui| { ui.label("New versions"); ComboBox::from_id_salt("updates").width(230.).selected_text(name(old)).show_ui(ui, |ui| for m in [Mode::Ask, Mode::Auto, Mode::Never] { ui.selectable_value(&mut self.up.mode, m, name(m)); }); }); if self.up.mode != old { self.up.save() }
        ui.label(dim(match self.up.mode { Mode::Ask => "The app asks GitHub for the newest version when it starts and twice a day. Nothing is downloaded until you say so.", Mode::Auto => "New versions are downloaded in the background and put in place when you close the app.", Mode::Never => "The app does not go online. You can still look for updates here." })); if ui.button("Close").clicked() { keep = false } keep
    }
    /// pauses what is running; the new version goes on with it
    fn hand_over(&mut self) { let ids = self.store.waiting(); self.leave(ids); self.store.pause_all(); self.up.going = true }
    fn leave(&mut self, runs: Vec<String>) {
        let setup = self.setup; let cur = self.cur.clone(); let d = if setup { let was = self.drafts.clone(); self.stash(); self.setup = true; std::mem::replace(&mut self.drafts, was) } else { self.drafts.clone() }; let kept = setup && (self.ed.armed() || !self.ed.layers.is_empty());
        if let Err(e) = self.up.leave(&serde_json::json!({ "from": update::HERE, "runs": runs, "cur": cur, "setup": kept, "drafts": d })) { crate::log::say(crate::log::Level::Warning, format!("What is open could not be noted for the new version: {e:#}")) }
    }
    /// every frame: looks for updates and installs one when its time has come
    pub(super) fn renew(&mut self, ctx: &Context) {
        self.up.tick(); if !matches!(self.up.phase(), Phase::Ready(_)) || self.quit || self.film.is_some() || self.store.busy() || !(self.up.soon || self.up.going) { return }
        if !self.up.going { self.leave(vec![]) } match self.up.install(true) { Ok(()) => { self.quit = true; ctx.send_viewport_cmd(ViewportCommand::Close) } Err(e) => { self.note = Some((format!("{e:#}"), RED)); self.dialog = Dialog::Update; if let Some(v) = self.up.found() { self.requeue(&v) } } }
    }
    /// when the window closes: an update that is ready goes in, if the person chose that
    pub(super) fn parting(&mut self) { if self.up.mode == Mode::Auto && !self.store.busy() && matches!(self.up.phase(), Phase::Ready(_)) { self.leave(vec![]); let _ = self.up.install(false); } }
    /// at the start: carry on where the version before stopped
    pub(super) fn arrive(&mut self) {
        let Some(v) = self.up.found() else { return }; let from = v["from"].as_str().unwrap_or("").to_string(); crate::log::say(crate::log::Level::Info, format!("First start after the update from {from}"));
        if let Ok(d) = serde_json::from_value::<Vec<Draft>>(v["drafts"].clone()) { if !d.is_empty() { self.setup = false; self.drafts = d; if v["setup"] == true { self.resume(0) } } } if let Some(c) = v["cur"].as_str().filter(|c| self.store.at(c).exists()) { let c = c.to_string(); self.visit(&c); if let Some(p) = &mut self.play { p.playing = false } }
        self.requeue(&v); if from != update::HERE { self.note = Some((format!("Updated from {from} to {}", update::HERE), GREEN)) }
    }
    fn requeue(&mut self, v: &serde_json::Value) { for id in v["runs"].as_array().into_iter().flatten().filter_map(|i| i.as_str()) { if let Err(e) = self.store.go_on(id) { crate::log::about(id, crate::log::Level::Warning, format!("Could not go on after the update: {e:#}")) } } }
}
fn name(m: Mode) -> &'static str { match m { Mode::Ask => "Tell me and let me choose", Mode::Auto => "Update by itself", Mode::Never => "Never look for updates" } }
