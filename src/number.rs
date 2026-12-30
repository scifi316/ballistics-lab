//! A number box that stays calm while you type: it keeps its size, changes nothing until you finish, and says so when a number is out of range.
use eframe::egui::{text::{CCursor, CCursorRange}, *};

const RED: Color32 = Color32::from_rgb(255, 122, 102);
#[derive(Clone)] struct Edit { text: String, fresh: bool }
#[derive(Clone)] struct Told { text: String, until: f64 }

pub struct Num<'a> { v: &'a mut f64, lo: f64, hi: f64, speed: f64, dec: usize, unit: &'a str, w: f32, inches: bool, tip: &'a str }
impl<'a> Num<'a> {
    pub fn new(v: &'a mut f64, r: std::ops::RangeInclusive<f64>) -> Num<'a> { Num { v, lo: *r.start(), hi: *r.end(), speed: 1., dec: 4, unit: "", w: 78., inches: false, tip: "" } }
    pub fn speed(mut self, s: f64) -> Self { self.speed = s; self }
    pub fn decimals(mut self, d: usize) -> Self { self.dec = d; self }
    pub fn unit(mut self, u: &'a str) -> Self { self.unit = u; self }
    pub fn width(mut self, w: f32) -> Self { self.w = w; self }
    pub fn tip(mut self, t: &'a str) -> Self { self.tip = t; self }
    /// lengths in mm: also takes "1/8 in"
    pub fn inches(mut self) -> Self { self.inches = true; self }

    /// true when the value has changed
    pub fn show(self, ui: &mut Ui, id: Id) -> bool {
        let (rect, _) = ui.allocate_exact_size(vec2(self.w, ui.spacing().interact_size.y), Sense::hover()); let now = ui.input(|i| i.time);
        let (ek, tk, dk, fk) = (id.with("edit"), id.with("told"), id.with("drag"), id.with("field"));
        let bubble = |ui: &Ui, t: &str, c: Color32| { // drawn over everything else, so that nothing below has to move
            let p = ui.ctx().layer_painter(LayerId::new(Order::Tooltip, id)); let g = p.layout_no_wrap(t.into(), FontId::proportional(12.5), c); let s = g.size() + vec2(14., 8.); let screen = ui.ctx().screen_rect();
            let q = Rect::from_min_size(pos2(rect.left().min(screen.right() - s.x - 4.), rect.bottom() + 4.), s); p.rect(q, 4., Color32::from_rgb(38, 28, 28), Stroke::new(1f32, c.gamma_multiply(0.6)), StrokeKind::Inside); p.galley(q.min + vec2(7., 4.), g, c)
        };
        let limits = || format!("{} to {}", show(self.lo, self.dec), show(self.hi, self.dec));
        if let Some(mut e) = ui.data(|d| d.get_temp::<Edit>(ek)) {
            if e.fresh { let mut s = text_edit::TextEditState::default(); s.cursor.set_char_range(Some(CCursorRange::two(CCursor::default(), CCursor::new(e.text.chars().count())))); s.store(ui.ctx(), fk); ui.memory_mut(|m| m.request_focus(fk)) }
            let val = parse(&e.text, self.inches); let good = val.is_some_and(|v| v >= self.lo && v <= self.hi); let clear = e.text.trim().is_empty();
            let step = ui.input_mut(|i| i.count_and_consume_key(Modifiers::NONE, Key::ArrowUp) as f64 - i.count_and_consume_key(Modifiers::NONE, Key::ArrowDown) as f64);
            if step != 0. { if let Some(v) = val { e.text = show(round(v + step * self.speed.max(10f64.powi(-(self.dec as i32))), self.dec).clamp(self.lo, self.hi), self.dec) } }
            ui.painter().rect(rect, 3., ui.visuals().extreme_bg_color, Stroke::new(1.5f32, if good || clear { Color32::from_rgb(90, 176, 255) } else { RED }), StrokeKind::Inside);
            let r = ui.scope_builder(UiBuilder::new().max_rect(rect.shrink2(vec2(6., 0.))), |ui| ui.add_sized(rect.shrink2(vec2(6., 0.)).size(), TextEdit::singleline(&mut e.text).id(fk).frame(false).margin(Margin::ZERO).vertical_align(Align::Center).clip_text(true).char_limit(24))).inner;
            let away = ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !rect.contains(p))); let esc = ui.input(|i| i.key_pressed(Key::Escape));
            if !e.fresh && (r.lost_focus() || away || esc || !ui.memory(|m| m.has_focus(fk))) {
                ui.data_mut(|d| d.remove::<Edit>(ek)); if away { ui.memory_mut(|m| m.surrender_focus(fk)) } ui.ctx().request_repaint(); if esc { return false }
                let tell = |ui: &Ui, t: String| ui.data_mut(|d| d.insert_temp(tk, Told { text: t, until: now + 3.5 }));
                let Some(v) = parse(&e.text, self.inches) else { if !e.text.trim().is_empty() { tell(ui, format!("Not a number. Kept {}.", show(*self.v, self.dec))) } return false };
                let c = round(v, self.dec).clamp(self.lo, self.hi); if v < self.lo { tell(ui, format!("Set to {}, the lowest allowed", show(self.lo, self.dec))) } else if v > self.hi { tell(ui, format!("Set to {}, the highest allowed", show(self.hi, self.dec))) }
                let ch = c != *self.v; *self.v = c; return ch
            }
            if !clear { match parse(&e.text, self.inches) { None => bubble(ui, "Type a number", RED), Some(v) if v < self.lo || v > self.hi => bubble(ui, &format!("Must be {}", limits()), RED), Some(v) if e.text.contains(|c: char| c.is_alphabetic() || c == '"' || c == '/') => bubble(ui, &format!("= {} mm", show(round(v, self.dec), self.dec)), Color32::from_rgb(151, 163, 176)), _ => {} } }
            e.fresh = false; ui.data_mut(|d| d.insert_temp(ek, e)); return false
        }
        let r = ui.interact(rect, id, Sense::click_and_drag()); let out = *self.v < self.lo || *self.v > self.hi || !self.v.is_finite();
        if ui.is_rect_visible(rect) {
            let w = ui.style().interact(&r); ui.painter().rect(rect, 3., w.weak_bg_fill, if out { Stroke::new(1.2f32, RED) } else { w.bg_stroke }, StrokeKind::Inside); let t = format!("{}{}", show(*self.v, self.dec), self.unit);
            ui.painter().with_clip_rect(rect.shrink(2.).intersect(ui.clip_rect())).text(rect.left_center() + vec2(8., 0.), Align2::LEFT_CENTER, t, TextStyle::Button.resolve(ui.style()), if out { RED } else { ui.visuals().text_color() });
        }
        if let Some(t) = ui.data(|d| d.get_temp::<Told>(tk)) { if now < t.until && !r.dragged() { bubble(ui, &t.text, Color32::from_rgb(240, 181, 74)); ui.ctx().request_repaint_after_secs(0.3) } else { ui.data_mut(|d| d.remove::<Told>(tk)) } }
        if r.clicked() || r.gained_focus() { ui.data_mut(|d| { d.insert_temp(ek, Edit { text: show(*self.v, self.dec), fresh: true }); d.remove::<Told>(tk) }); ui.ctx().request_repaint(); return false }
        if r.drag_started() { ui.data_mut(|d| d.insert_temp(dk, *self.v)) }
        if r.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal); let d = r.drag_delta(); let fine = if ui.input(|i| i.modifiers.shift) { 0.1 } else { 1. }; let raw: f64 = ui.data(|x| x.get_temp(dk)).unwrap_or(*self.v) + (d.x - d.y) as f64 * self.speed * fine; let raw = raw.clamp(self.lo, self.hi); ui.data_mut(|x| x.insert_temp(dk, raw));
            let n = ((-(self.speed * fine).log10()).ceil().max(0.) as usize).min(self.dec); let v = round(raw, n).clamp(self.lo, self.hi); if v != *self.v && d != Vec2::ZERO { *self.v = v; return true } return false
        }
        r.on_hover_cursor(CursorIcon::ResizeHorizontal).on_hover_text(format!("{}{}. Click to type, or drag sideways.{}", self.tip, limits(), if self.inches { " Inches work too, such as 1/8 in." } else { "" })); false
    }
}

fn round(v: f64, d: usize) -> f64 { let k = 10f64.powi(d as i32); let r = (v * k).round() / k; if r == 0. { 0. } else if r.is_finite() { r } else { v } }
pub fn show(v: f64, d: usize) -> String { let s = format!("{v:.d$}"); if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s } }
/// "3.2", "3,2", "1/8 in", "1 1/4\"", "12 mm"; nothing for anything that is not an ordinary number
pub fn parse(s: &str, inches: bool) -> Option<f64> {
    let s = s.trim().to_lowercase(); let (mut t, mut k) = (s.as_str(), 1.);
    if inches { for (u, f) in [("inches", 25.4), ("inch", 25.4), ("in", 25.4), ("\"", 25.4), ("mm", 1.)] { if let Some(q) = t.strip_suffix(u) { t = q.trim_end(); k = f; break } } }
    let t = if t.contains('.') { t.to_string() } else { t.replace(',', ".") }; let plain = |q: &str| -> Option<f64> { if q.is_empty() || !q.chars().all(|c| c.is_ascii_digit() || ".-+".contains(c)) { return None } q.parse().ok() };
    let part = |q: &str| -> Option<f64> { match q.split_once('/') { Some((a, b)) => { let (a, b) = (plain(a.trim())?, plain(b.trim())?); if b == 0. { None } else { Some(a / b) } } None => plain(q) } };
    let v = match t.split_once(' ') { Some((a, b)) if b.contains('/') && !a.contains('/') => plain(a)? + part(b.trim())?, _ => part(&t)? } * k; v.is_finite().then_some(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn numbers() {
        for (s, v) in [("8", Some(8.)), (" 3.175 ", Some(3.175)), ("3,5", Some(3.5)), ("1/8 in", Some(3.175)), ("1 1/4\"", Some(31.75)), ("0.05in", Some(1.27)), ("12 mm", Some(12.)), ("-5", Some(-5.)), ("nan", None), ("inf", None), ("1e300", None), ("", None), ("-", None), ("1/0", None), ("abc", None), ("99999999999999999999", Some(1e20))] { let p = parse(s, true); assert!(match (p, v) { (Some(a), Some(b)) => (a - b).abs() < 1e-9 * b.abs().max(1.), (None, None) => true, _ => false }, "{s}: {p:?}") }
        assert_eq!(parse("1/8 in", false), None); assert_eq!((show(8., 4), show(1.27, 4), show(0.1 + 0.2, 4), show(100., 0)), ("8".into(), "1.27".into(), "0.3".into(), "100".into()));
    }
}
