//! The window for updates: what is new, and the way to the download page.
use super::*;
use crate::update::{self, Mode, Phase};

impl App {
    /// next to the name at the top: the version, or the way to the new one
    pub(super) fn version(&mut self, ui: &mut Ui) {
        let (t, c) = match self.up.phase() { Phase::Found(n) => (format!("Version {} is out", n.version), BLUE), _ => (update::HERE.to_string(), DIM) };
        let b = Button::new(RichText::new(t).color(c).size(12.5)); if ui.add(if c == DIM { b.frame(false) } else { b.stroke(Stroke::new(1f32, c)) }).on_hover_text("Version and updates").clicked() { self.dialog = Dialog::Update }
    }
    /// what the window for updates shows; false closes it
    pub(super) fn news(&mut self, ui: &mut Ui) -> bool {
        let mut keep = true; ui.set_width(460.); let ph = self.up.phase(); ui.label(format!("This is version {}.", update::HERE));
        if let Phase::Found(n) = &ph {
            ui.label(RichText::new(format!("Version {} is available", n.version)).heading()); ScrollArea::vertical().max_height(300.).show(ui, |ui| { ui.set_width(450.); ui.label(&n.notes) }); ui.add_space(4.);
            ui.label(dim("Download the zip, extract all of it to a new folder, and close this app. To keep your runs and settings, copy the data folder from here to the new one."));
            ui.horizontal(|ui| { if ui.add(Button::new(RichText::new("Open the download page").color(BG)).fill(BLUE)).on_hover_text(n.page()).clicked() { ui.ctx().open_url(OpenUrl::new_tab(n.page())) } if ui.button("Show this app's folder").clicked() { if let Ok(e) = std::env::current_exe() { let _ = std::process::Command::new("explorer").arg("/select,").arg(e).spawn(); } } });
        } else {
            match &ph { Phase::Checking => { ui.label(dim("Looking for a new version")); } Phase::Newest => { ui.label("It is the newest one."); } Phase::Failed(e) => { ui.label(RichText::new(e).color(AMBER)); } _ => {} }
            if self.up.source() { ui.label(dim("Built from source: get new versions with git.")); } else if ui.add_enabled(!matches!(ph, Phase::Checking), Button::new("Look for updates now")).clicked() { self.up.check() }
        }
        ui.separator(); let mut on = self.up.mode == Mode::Ask; if ui.checkbox(&mut on, "Tell me about new versions").changed() { self.up.mode = if on { Mode::Ask } else { Mode::Never }; self.up.save() }
        ui.label(dim(if on { "The app asks GitHub for the newest version when it starts and twice a day. Nothing is downloaded." } else { "The app does not go online by itself. You can still look for updates here." })); if ui.button("Close").clicked() { keep = false } keep
    }
}
