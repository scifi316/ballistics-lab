//! What happened when: finds the events of a recording, steps through time, and draws the scrubber.
use crate::record::{Frame, Meta};
use eframe::egui::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Fired, Hit, Half, Moves, Tears, Head, Skin, Peak, Through, Caught }
#[derive(Clone, Debug)]
pub struct Event { pub at: usize, pub t: f64, pub shot: usize, pub kind: Kind, pub text: String }
impl Kind {
    pub fn color(self) -> Color32 { match self { Kind::Fired => Color32::from_rgb(228, 232, 236), Kind::Hit => Color32::from_rgb(90, 176, 255), Kind::Half => Color32::from_rgb(140, 160, 185), Kind::Moves => Color32::from_rgb(95, 201, 138), Kind::Peak => Color32::from_rgb(60, 170, 110), Kind::Tears => Color32::from_rgb(240, 181, 74), Kind::Head | Kind::Through | Kind::Skin => Color32::from_rgb(255, 122, 102), Kind::Caught => Color32::from_rgb(95, 201, 138) } }
    pub fn short(self) -> &'static str { match self { Kind::Fired => "fired", Kind::Hit => "hit", Kind::Half => "half speed", Kind::Moves => "back moves", Kind::Tears => "tears", Kind::Head => "reaches head", Kind::Skin => "skin breaks", Kind::Peak => "peak bulge", Kind::Through => "through", Kind::Caught => "outcome" } }
}

/// Events of every shot in time order. Times are those of the recorded frames, so they are as exact as the frame spacing.
pub fn events(m: &Meta) -> Vec<Event> {
    let mut o = vec![]; let f = &m.frames; let many = m.shots.len() > 1;
    for k in 0..m.shots.len() {
        let Some(i0) = f.iter().position(|q| q.shot == k + 1) else { continue }; let i1 = f.iter().position(|q| q.shot > k + 1).unwrap_or(f.len()); let r = &f[i0..i1]; let (v0, b0) = (r[0].v, r[0].bulge); let who = if many { format!("Shot {}: ", k + 1) } else { String::new() };
        let mut add = |i: usize, kind: Kind, text: String| o.push(Event { at: i0 + i, t: r[i].t, shot: k, kind, text: format!("{who}{text}") }); let first = |g: &dyn Fn(&Frame) -> bool| r.iter().position(g);
        let settled = i0 > 0 && r[0].t - f[i0 - 1].t > 12.0; add(0, Kind::Fired, format!("fired at {v0:.0} m/s{}", if settled { ", panel settled first" } else { "" }));
        let hit = first(&|q| q.tip >= 0.0); if let Some(i) = hit { add(i, Kind::Hit, "hits the armor".into()) }
        if let Some(i) = first(&|q| q.bulge > b0 + 0.5) { add(i, Kind::Moves, "back face starts to move".into()) }
        if let Some(i) = first(&|q| q.v < 0.5 * v0) { add(i, Kind::Half, "bullet down to half its speed".into()) }
        let d = m.shots[k].dia.max(1.0); if let Some(i) = first(&|q| q.torn > 0.2 * std::f64::consts::PI * d * d / 4.0) { add(i, Kind::Tears, "back face tears open".into()) }
        if m.head.is_some() { let (d0, h0) = (r[0].dent, r[0].hole); if let Some(i) = first(&|q| q.dent > d0 + 0.3) { add(i, Kind::Head, "the head is touched".into()) } if let Some(i) = first(&|q| q.deep > r[0].deep || q.hole > h0 + 0.1 * std::f64::consts::PI * d * d / 4.0) { add(i, Kind::Skin, "the skin breaks".into()) } }
        else if m.standoff > 0.0 { if let Some(i) = first(&|q| q.bulge + q.travel.max(0.0) >= m.standoff) { add(i, Kind::Head, format!("back face reaches the head, {} mm", m.standoff)) } }
        let Some(s) = m.result.as_ref().and_then(|x| x.shots.get(k)) else { continue };
        if s.verdict != "perforated" { let i = (0..r.len()).max_by(|&a, &b| r[a].bulge.total_cmp(&r[b].bulge).then(b.cmp(&a))).unwrap(); if r[i].bulge > b0 + 0.5 { add(i, Kind::Peak, format!("largest bulge, {:.1} mm", r[i].bulge)) } }
        let e = if s.end > 0.0 { r.iter().position(|q| q.t >= s.end - 1e-3) } else { None }.unwrap_or(r.len() - 1);
        match s.verdict.as_str() { "perforated" => add(e, Kind::Through, format!("went through, {:.0} m/s left", s.vr)), "stopped" => add(e, Kind::Caught, "outcome: stopped".into()), "cracked" => add(e, Kind::Caught, "outcome: stopped, back face torn".into()), "deflected" => add(e, Kind::Caught, "outcome: deflected".into()), _ => {} }
    }
    o.sort_by(|a, b| a.at.cmp(&b.at)); o
}

#[derive(Clone, Copy, PartialEq)] pub enum Step { Frame, Us(f64) }
pub fn nearest(f: &[Frame], t: f64) -> usize { let i = f.partition_point(|q| q.t < t); if i == 0 { 0 } else if i >= f.len() || t - f[i - 1].t <= f[i].t - t { i - 1 } else { i } }
/// Where a step of `n` units ends up; always moves by at least one frame unless it is at the end.
pub fn step(f: &[Frame], at: usize, s: Step, n: i32) -> usize {
    let last = f.len() as i64 - 1; let one = (at as i64 + n.signum() as i64).clamp(0, last) as usize;
    match s { Step::Frame => (at as i64 + n as i64).clamp(0, last) as usize, Step::Us(u) => { let i = nearest(f, f[at].t + u * n as f64); if n > 0 { i.max(one) } else { i.min(one) } } }
}
pub fn jump(ev: &[Event], at: usize, fwd: bool) -> Option<usize> { if fwd { ev.iter().map(|e| e.at).find(|&i| i > at) } else { ev.iter().rev().map(|e| e.at).find(|&i| i < at) } }

/// Visible part of the timeline; None shows all of it.
#[derive(Default, Clone, Copy)] pub struct Zoom(pub Option<(f64, f64)>);

pub fn show(ui: &mut Ui, f: &[Frame], ev: &[Event], at: usize, zoom: &mut Zoom, playing: bool, shots: &[Color32]) -> Option<usize> {
    let (r, s) = ui.allocate_exact_size(vec2(ui.available_width(), 66.), Sense::click_and_drag()); let p = ui.painter_at(r); p.rect_filled(r, 5., Color32::from_rgb(12, 14, 17)); let end = f.last().unwrap().t.max(1e-6); let (dim, edge) = (Color32::from_rgb(151, 163, 176), Color32::from_rgb(45, 52, 61));
    let q = Rect::from_min_max(r.min + vec2(14., 25.), r.max - vec2(14., 20.)); let (mut a, mut b) = zoom.0.unwrap_or((0., end)); if a >= end { a = 0.; b = end; zoom.0 = None } let w = q.width() as f64; let now = f[at].t;
    if s.hovered() { let (d, h) = ui.input(|i| (i.raw_scroll_delta.y + i.zoom_delta().ln() * 200., i.pointer.hover_pos())); if d != 0. { let c = h.map_or(0.5, |h| ((h.x - q.left()) as f64 / w).clamp(0., 1.)); let t = a + c * (b - a); let n = ((b - a) * (-d as f64 * 0.006).exp()).clamp(4., end); a = t - c * n; b = a + n } }
    if s.dragged_by(PointerButton::Secondary) || s.dragged_by(PointerButton::Middle) { let d = -(s.drag_delta().x as f64) / w * (b - a); a += d; b += d } let was = s.id.with("at"); let moved = ui.data_mut(|d| { let o: Option<usize> = d.get_temp(was); d.insert_temp(was, at); o != Some(at) }); if (playing || moved) && b - a < end && (now < a || now > b) { let n = b - a; a = now - n * if playing { 0.1 } else { 0.5 }; b = a + n }
    let n = b - a; if n >= end * 0.999 { a = 0.; b = end; zoom.0 = None } else { a = a.clamp(0., end - n); b = a + n; zoom.0 = Some((a, b)) } if s.double_clicked() { zoom.0 = None; (a, b) = (0., end) }
    let x = |t: f64| q.left() + ((t - a) / (b - a) * w) as f32; let t_at = |x: f32| a + (x - q.left()) as f64 / w * (b - a); let seen = |t: f64| t >= a - 1e-9 && t <= b + 1e-9;
    // a band for each shot, then a tick for each recorded frame
    let c = q.center().y; for k in 0..shots.len() { let i0 = f.iter().position(|q| q.shot == k + 1); let Some(i0) = i0 else { continue }; let i1 = f.iter().rposition(|q| q.shot == k + 1).unwrap(); let (u, v) = (x(f[i0].t.max(a)), x(f[i1].t.min(b))); if v > u { p.rect_filled(Rect::from_min_max(pos2(u, c - 3.), pos2(v, c + 3.)), 2., shots[k].gamma_multiply(0.35)); } }
    let vis: Vec<&Frame> = f.iter().filter(|q| seen(q.t)).collect(); if vis.len() > 1 && q.width() / vis.len() as f32 > 2.5 { for v in &vis { p.vline(x(v.t), Rangef::new(c - 3., c + 3.), Stroke::new(1f32, Color32::from_white_alpha(70))); } }
    let st = [0.5, 1., 2., 5., 10., 20., 50., 100., 200., 500., 1000.].into_iter().find(|s| w / ((b - a) / s) >= 62.).unwrap_or(2000.); let mut t = (a / st).ceil() * st; while t <= b + 1e-9 { p.vline(x(t), Rangef::new(q.bottom(), q.bottom() + 4.), Stroke::new(1f32, edge)); p.text(pos2(x(t), q.bottom() + 4.), Align2::CENTER_TOP, if x(t) > r.right() - 38. { String::new() } else if st < 1. { format!("{t:.1}") } else { format!("{t:.0}") }, FontId::proportional(11.), dim); t += st } p.text(r.right_bottom() - vec2(6., 3.), Align2::RIGHT_BOTTOM, "µs", FontId::proportional(11.), dim);
    // event markers, with a name where there is room for one
    let mut free = r.left(); for (k, e) in ev.iter().enumerate() { if !seen(e.t) { continue } let u = x(e.t); let g = e.kind.color(); p.vline(u, Rangef::new(q.top() - 2., c + 5.), Stroke::new(1.5f32, g)); let y = q.top() - 3.; if e.kind == Kind::Fired { p.add(Shape::convex_polygon(vec![pos2(u - 4., y - 5.), pos2(u + 5., y), pos2(u - 4., y + 5.)], g, Stroke::NONE)); } else { p.add(Shape::convex_polygon(vec![pos2(u, y - 5.), pos2(u + 5., y), pos2(u, y + 5.), pos2(u - 5., y)], g, Stroke::NONE)); }
        let l = p.layout_no_wrap(e.kind.short().to_string(), FontId::proportional(11.), dim); let next = ev[k + 1..].iter().filter(|o| seen(o.t) && o.at != e.at).map(|o| x(o.t)).next().unwrap_or(f32::MAX); let (u0, u1) = (u + 8., u + 10. + l.size().x); if u0 > free && u1 < next - 5. && u1 < r.right() { p.galley(pos2(u0, y - 8.), l, dim); free = u1 + 4. } }
    let u = x(now); if seen(now) { p.vline(u, r.y_range(), Stroke::new(2f32, Color32::WHITE)); p.circle_filled(pos2(u, c), 6., Color32::WHITE); }
    let near = |h: Pos2| { ev.iter().filter(|e| seen(e.t) && (x(e.t) - h.x).abs() < 6.).min_by(|a, b| (x(a.t) - h.x).abs().total_cmp(&(x(b.t) - h.x).abs())).map(|e| e.at) };
    let mut go = None; if s.clicked() { if let Some(h) = s.interact_pointer_pos() { go = Some(if h.y < c { near(h) } else { None }.unwrap_or_else(|| nearest(f, t_at(h.x)))) } }
    let id = s.id.with("fine"); if s.drag_started() { ui.data_mut(|d| { d.insert_temp(id, now); }); } if s.dragged_by(PointerButton::Primary) { if let Some(h) = s.interact_pointer_pos() { if ui.input(|i| i.modifiers.shift) { let t: f64 = ui.data(|d| d.get_temp(id)).unwrap_or(now) + s.drag_delta().x as f64 / w * (b - a) * 0.1; ui.data_mut(|d| { d.insert_temp(id, t); }); go = Some(nearest(f, t)) } else { let t = t_at(h.x); ui.data_mut(|d| { d.insert_temp(id, t); }); go = Some(nearest(f, t)) } } }
    if let Some(h) = s.hover_pos().filter(|_| !s.dragged()) { let i = nearest(f, t_at(h.x)); let mut v: Vec<&Event> = ev.iter().filter(|e| (x(e.t) - h.x).abs() < 6. && seen(e.t)).collect(); v.dedup_by(|a, b| a.text == b.text); s.on_hover_ui_at_pointer(|ui| { if v.is_empty() { ui.label(format!("{:.1} µs", f[i].t)); } for e in v { ui.horizontal(|ui| { ui.label(RichText::new(format!("{:.1} µs", e.t)).strong()); ui.colored_label(e.kind.color(), &e.text); }); } }); }
    go
}
