//! Lists of bullets and materials with a search field and quick filters.
use crate::model::*;
use eframe::egui::*;

const DIM: Color32 = Color32::from_rgb(151, 163, 176);
pub struct Item<'a> { pub key: &'a str, pub name: &'a str, pub group: &'a str, pub note: String, pub color: Option<Color32>, pub tags: u32, pub more: &'a str, pub tip: &'a str }
#[derive(Clone, Default)] struct State { find: String, tag: usize, was: bool }

/// Speed of sound in air at 15 °C, m/s
pub const SOUND: f64 = 340.3;
pub fn pace(v: f64) -> String { let m = v / SOUND; if m < 1. { format!("subsonic, Mach {m:.2}") } else { format!("supersonic, Mach {m:.1}") } }
const BULLET: [&str; 5] = ["All", "Subsonic", "Supersonic", "Armor piercing", "Hollow point"];
/// A bullet is armor piercing if it is listed as one or has a hard insert; some, such as the 4.6 mm DM11, are hard all the way through and have none.
fn tags(b: &Bullet, l: &Library) -> u32 { let hard = |k: &str| l.mat(k).is_some_and(|m| m.get("A") >= 1000.); (if b.v < SOUND { 2 } else { 4 }) | if b.group == "Armor piercing" || !b.pen.is_empty() && hard(&b.pen) { 8 } else { 0 } | if b.cav_d > 0. || b.name.contains("HP") { 16 } else { 0 } }
const MATERIAL: [&str; 7] = ["All", "Steel", "Light metal", "Heavy metal", "Ceramic", "Fiber", "Soft"];
fn kind(m: &Material) -> u32 { let g = m.text("group"); if m.kind() == "fibre" { 32 } else if m.kind() == "ceramic" { 16 } else if m.kind() == "foam" { 64 } else if g == "Steel" { 2 } else if g == "Aluminum and magnesium" || g == "Titanium" { 4 } else if g.starts_with("Plastic") || g.starts_with("Soft") { 64 } else if g.starts_with("Heavy") { if m.name().to_lowercase().contains("steel") { 2 } else { 8 } } else if m.get("rho") > 8.2 { 8 } else if m.get("rho") > 6. { 2 } else if m.get("rho") > 1.6 { 4 } else { 64 } }

/// the chosen key, if a choice was made just now
pub fn list(ui: &mut Ui, id: &str, width: f32, shown: &str, chips: &[&str], items: Vec<Item>, now: &str) -> Option<String> {
    let sid = ui.make_persistent_id((id, "find")); let mut st: State = ui.data(|d| d.get_temp(sid)).unwrap_or_default(); let mut out = None;
    // As tall as the larger space above or below the button allows. Only the list itself may scroll, never the whole popup.
    let (y, s) = (ui.next_widget_position().y, ui.ctx().screen_rect()); let tall = ((s.bottom() - y).max(y - s.top()) - ui.spacing().interact_size.y - 28.).clamp(180., 540.);
    let r = ComboBox::from_id_salt(id).width(width).height(tall + 60.).truncate().selected_text(shown).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show_ui(ui, |ui| {
        ui.set_min_width(350.); let top = ui.cursor().top(); let f = ui.add(TextEdit::singleline(&mut st.find).hint_text("Search").desired_width(f32::INFINITY)); if !st.was { f.request_focus() } let enter = f.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        ui.horizontal_wrapped(|ui| { ui.spacing_mut().item_spacing.x = 4.; for (i, c) in chips.iter().enumerate() { if ui.selectable_label(st.tag == i, *c).clicked() { st.tag = i } } }); ui.separator();
        let words: Vec<String> = st.find.to_lowercase().split_whitespace().map(String::from).collect(); let hit: Vec<&Item> = items.iter().filter(|x| (st.tag == 0 || x.tags >> st.tag & 1 == 1) && { let n = format!("{} {} {} {}", x.name, x.group, x.note, x.more).to_lowercase(); words.iter().all(|w| n.contains(w.as_str())) }).collect();
        if enter { out = hit.iter().find(|x| !x.key.is_empty()).map(|x| x.key.to_string()) }
        let room = (tall - (ui.cursor().top() - top)).max(60.); ScrollArea::vertical().max_height(room).min_scrolled_height(room).auto_shrink([false, true]).show(ui, |ui| { let mut g = ""; if hit.is_empty() { ui.label(RichText::new("Nothing matches").color(DIM)); }
            for x in hit { if x.group != g { g = x.group; ui.add_space(4.); ui.label(RichText::new(g).color(DIM).size(12.)); }
                let (q, s) = ui.allocate_exact_size(vec2(ui.available_width(), 23.), Sense::click()); if !ui.is_rect_visible(q) { continue } let on = x.key == now; if on || s.hovered() { ui.painter().rect_filled(q, 3., if on { Color32::from_rgb(38, 82, 122) } else { Color32::from_rgb(40, 48, 57) }); }
                let mut u = q.left() + 8.; if let Some(c) = x.color { ui.painter().rect_filled(Rect::from_center_size(pos2(u + 5., q.center().y), vec2(10., 10.)), 2., c); u += 18. } let f = FontId::proportional(13.); let n = ui.painter().layout_no_wrap(x.note.clone(), FontId::proportional(12.), DIM); let w = n.size().x; ui.painter().galley(pos2(q.right() - 8. - w, q.center().y - n.size().y / 2.), n, DIM);
                ui.painter().with_clip_rect(Rect::from_min_max(q.min, pos2(q.right() - w - 14., q.bottom())).intersect(ui.clip_rect())).text(pos2(u, q.center().y), Align2::LEFT_CENTER, x.name, f, ui.visuals().text_color());
                let s = if x.tip.is_empty() { s } else { s.on_hover_text(x.tip) }; if s.clicked() { out = Some(x.key.to_string()) } } });
        if out.is_some() { ui.memory_mut(|m| m.close_popup()) }
    });
    st.was = r.inner.is_some() && out.is_none(); if !st.was { st.find.clear() } ui.data_mut(|d| d.insert_temp(sid, st)); out.filter(|k| k != now)
}
pub fn bullet(ui: &mut Ui, l: &Library, id: &str, width: f32, shown: &str, now: &str, first: Option<&str>) -> Option<String> {
    let mut v: Vec<Item> = first.iter().map(|n| Item { key: "", name: n, group: "", note: String::new(), color: None, tags: !0, more: "", tip: "" }).collect(); v.extend(l.bullets.iter().map(|(k, b)| Item { key: k, name: &b.name, group: &b.group, note: format!("{:.0} m/s", b.v), color: None, tags: tags(b, l), more: if tags(b, l) & 8 > 0 { "ap armor piercing" } else if b.v < SOUND { "subsonic" } else { "supersonic" }, tip: &b.source })); list(ui, id, width, shown, &BULLET, v, now)
}
pub fn material(ui: &mut Ui, l: &Library, id: &str, width: f32, now: &mut String, none: bool) -> bool {
    let shown = l.mat(now).map_or(if now.is_empty() { "None" } else { now.as_str() }, |m| m.name()).to_string(); let c = |m: &Material| { let c = m.rgb().map(|x| (x * 255.) as u8); Color32::from_rgb(c[0], c[1], c[2]) };
    let mut v: Vec<Item> = none.then_some(Item { key: "", name: "None", group: "", note: String::new(), color: None, tags: !0, more: "", tip: "" }).into_iter().collect(); let mut m: Vec<Item> = l.materials.iter().map(|(k, m)| Item { key: k, name: m.name(), group: if m.custom() { "My materials" } else if m.text("group").is_empty() { "From this run" } else { m.text("group") }, note: format!("{:.2} g/cm³, {}", m.get("rho"), m.text("confidence")), color: Some(c(m)), tags: kind(m), more: "", tip: m.text("source") }).collect();
    let mut order: Vec<&str> = vec![]; for x in &m { if !order.contains(&x.group) { order.push(x.group) } } m.sort_by_key(|x| (x.group != "My materials", order.iter().position(|g| *g == x.group))); v.extend(m);
    match list(ui, id, width, &shown, &MATERIAL, v, now) { Some(k) => { *now = k; true } None => false }
}

#[cfg(test)] mod tests {
    use super::*;
    /// nothing in the library may be missing from the tab it belongs to
    #[test] fn every_tab_is_complete() {
        let l = Library::load(std::path::Path::new("none")); let miss = |f: &dyn Fn(&Bullet) -> bool, t: usize| l.bullets.iter().filter(|b| f(&b.1) && tags(&b.1, &l) >> t & 1 == 0).map(|b| b.1.name.clone()).collect::<Vec<_>>(); let none: Vec<String> = vec![];
        assert_eq!(miss(&|b| b.group == "Armor piercing" || b.name.ends_with(" AP"), 3), none); assert_eq!(miss(&|b| b.name.contains("HP"), 4), none); assert_eq!(miss(&|b| b.name.contains("subsonic"), 1), none);
        assert_eq!(l.materials.iter().filter(|m| kind(&m.1) == 0).map(|m| m.1.name().to_string()).collect::<Vec<_>>(), none);
        assert!(l.materials.iter().all(|m| kind(&m.1).trailing_zeros() < MATERIAL.len() as u32));
    }
}
