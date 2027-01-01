//! The developer console: a window of its own with messages and the health of the running simulation.
use super::*;
use crate::log::{self, Entry, Level};

pub struct Console { pub open: bool, /// which levels are shown
    show: [bool; 3], find: String, follow: bool, only: bool, seen: u64, kept: Vec<Entry>, at: u64, cleared: f64 }
impl Default for Console { fn default() -> Self { Console { open: false, show: [true; 3], find: String::new(), follow: true, only: false, seen: 0, kept: vec![], at: u64::MAX, cleared: 0.0 } } }
fn tint(l: Level) -> Color32 { match l { Level::Info => DIM, Level::Warning => AMBER, Level::Error => RED } }

impl Console {
    /// The button in the bottom bar. It takes the color of the worst message that has not been seen.
    pub fn button(&mut self, ui: &mut Ui) {
        let n = log::count(); let new = n.saturating_sub(self.seen) as usize; let worst = if self.open { self.seen = n; None } else { log::ALL.lock().unwrap().iter().rev().take(new).map(|e| e.level).max().filter(|l| *l > Level::Info) };
        let t = RichText::new("Console").size(12.5); let r = ui.add(Button::new(match worst { Some(l) => t.color(tint(l)), None => t }).selected(self.open)).on_hover_text(match worst { Some(Level::Error) => "There are new errors (F12)", Some(_) => "There are new warnings (F12)", None => "Messages and health of the simulation (F12)" }); if r.clicked() { self.toggle() }
    }
    pub fn toggle(&mut self) { self.open = !self.open; self.seen = log::count() }
    pub fn show(&mut self, ctx: &Context, store: &Store, cur: Option<&str>) {
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F12)) { self.toggle() } if !self.open { return }
        if self.at != log::count() { self.at = log::count(); self.kept = log::ALL.lock().unwrap().iter().cloned().collect() }
        let mut open = true; let b = ViewportBuilder::default().with_title("Ballistics Lab console").with_inner_size([860., 460.]).with_min_inner_size([520., 260.]);
        ctx.show_viewport_immediate(ViewportId::from_hash_of("console"), b, |ctx, class| {
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F12)) || ctx.input(|i| i.viewport().close_requested()) { open = false }
            if class == ViewportClass::Embedded { let mut keep = true; egui::Window::new("Console").open(&mut keep).default_size([860., 420.]).show(ctx, |ui| self.body(ui, store, cur)); if !keep { open = false } } else { CentralPanel::default().frame(Frame::new().fill(PANEL).inner_margin(10.)).show(ctx, |ui| self.body(ui, store, cur)); }
            ctx.request_repaint_after_secs(0.5);
        });
        if !open { self.toggle() }
    }
    fn body(&mut self, ui: &mut Ui, store: &Store, cur: Option<&str>) {
        self.health(ui, store, cur); ui.separator();
        let count = |l: Level| self.kept.iter().filter(|e| e.level == l && e.time > self.cleared).count(); let n = [Level::Error, Level::Warning, Level::Info].map(|l| (l, count(l)));
        ui.horizontal(|ui| {
            for (l, n) in n { let on = &mut self.show[l as usize]; let t = format!("{} {n}", match l { Level::Error => "Errors", Level::Warning => "Warnings", Level::Info => "Info" }); if ui.selectable_label(*on, RichText::new(t).color(if n > 0 { tint(l) } else { DIM })).clicked() { *on = !*on } }
            ui.add(TextEdit::singleline(&mut self.find).hint_text("Search").desired_width(160.)); ui.checkbox(&mut self.only, "This run only"); ui.checkbox(&mut self.follow, "Newest in view");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| { if ui.button("Clear").on_hover_text("Empties this window. The log file keeps everything").clicked() { self.cleared = self.kept.last().map_or(0.0, |e| e.time) } if ui.button("Copy").on_hover_text("Copies the messages shown").clicked() { let t: String = self.list(cur).iter().map(|e| format!("{} {} {} {}\r\n", log::stamp(e.time, true), e.level.name(), e.run, e.text)).collect(); ui.ctx().copy_text(t) } });
        });
        let v = self.list(cur); let mono = FontId::monospace(12.5); if v.is_empty() { ui.label(dim("No messages")); }
        ScrollArea::vertical().auto_shrink([false, false]).stick_to_bottom(self.follow).show_rows(ui, 18., v.len(), |ui, r| { ui.spacing_mut().interact_size.y = 18.; for e in &v[r] {
            ui.horizontal(|ui| { ui.label(RichText::new(log::stamp(e.time, false)).font(mono.clone()).color(DIM)); ui.add_sized([62., 16.], Label::new(RichText::new(e.level.name()).font(mono.clone()).color(tint(e.level)))); ui.label(RichText::new(if e.run.is_empty() { "app       " } else { &e.run }).font(mono.clone()).color(DIM)); ui.add(Label::new(RichText::new(&e.text).font(mono.clone()).color(if e.level == Level::Info { TEXT } else { tint(e.level) })).truncate()).on_hover_text(&e.text); });
        } });
    }
    fn list(&self, cur: Option<&str>) -> Vec<&Entry> { let f = self.find.to_lowercase(); self.kept.iter().filter(|e| e.time > self.cleared && self.show[e.level as usize] && (!self.only || Some(e.run.as_str()) == cur) && (f.is_empty() || format!("{} {}", e.run, e.text).to_lowercase().contains(&f))).collect() }
    /// what the solver last saw of the run on screen, or of the one being calculated
    fn health(&self, ui: &mut Ui, store: &Store, cur: Option<&str>) {
        let runs = store.runs.lock().unwrap(); let r = runs.iter().find(|r| r.status == "running" && !r.search).or(runs.iter().find(|r| Some(r.id.as_str()) == cur)); let Some((r, h)) = r.filter(|r| r.health.given > 0.0).map(|r| (r, &r.health)) else { ui.label(dim("Energy and health show here once a simulation runs")); return };
        let all = h.moving + h.used; let share = all / h.given; let item = |ui: &mut Ui, n: &str, v: String, c: Color32, tip: &str| { ui.vertical(|ui| { ui.label(dim(n)); ui.label(RichText::new(v).color(c)).on_hover_text(tip); }); ui.add_space(14.); };
        ui.horizontal(|ui| {
            item(ui, if r.status == "running" { "Calculating" } else { "Run" }, format!("{}, {:.0} µs", r.id, r.t), TEXT, &r.name); item(ui, "Energy balance", format!("{:.0}%", share * 100.), if share > 1.15 { RED } else if share > 1.02 { AMBER } else { GREEN }, "Moving energy plus energy used up, as a share of what the bullets brought. It may fall, but not go above 100%");
            item(ui, "Moving", format!("{:.0} J", h.moving), TEXT, "Kinetic energy of everything"); item(ui, "Used up", format!("{:.0} J", h.used), TEXT, "Energy spent on bending and breaking material"); item(ui, "Fastest piece", format!("{:.0} m/s", h.top), TEXT, "Top speed of any particle since the last look"); item(ui, "Left the grid", h.lost.to_string(), TEXT, "Loose particles that flew out of the space that is calculated"); item(ui, "Started over", r.tries.to_string(), if r.tries > 0 { AMBER } else { TEXT }, "How often the run was repeated with shorter time steps");
        });
    }
}
