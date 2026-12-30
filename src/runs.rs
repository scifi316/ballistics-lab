//! The list of stored runs as a table: sort, filter, compare, select and delete.
use super::*;
use std::collections::HashSet;

#[derive(Clone, Copy, PartialEq, Debug)] pub enum Sort { Date, Name, Outcome, Bulge, Gap, Left, Thick, Weight, Grid, Took, Size }
/// quick orders for the list at the side
pub const ORDER: [(&str, Sort, bool); 8] = [("Newest", Sort::Date, true), ("Oldest", Sort::Date, false), ("Name", Sort::Name, false), ("Outcome", Sort::Outcome, false), ("Smallest bulge", Sort::Bulge, false), ("Lightest armor", Sort::Weight, false), ("Most storage", Sort::Size, true), ("Longest calculation", Sort::Took, true)];
const OUTCOMES: [&str; 8] = ["Any outcome", "Went through", "Stopped", "Deflected", "Head was hit", "Paused", "Not finished", "Speed searches"];
const AGES: [(&str, f64); 5] = [("Any age", 0.), ("Older than an hour", 3600.), ("Older than a day", 86400.), ("Older than a week", 604800.), ("Older than 30 days", 2592000.)];
const SIZES: [(&str, u64); 4] = [("Any size", 0), ("Over 50 MB", 50 << 20), ("Over 200 MB", 200 << 20), ("Over 500 MB", 500 << 20)];

#[derive(Clone, Default)] pub struct Filter { pub find: String, pub outcome: usize, pub age: usize, pub size: usize }
pub struct Manage { filter: Filter, sort: Sort, down: bool, picked: HashSet<String>, sure: bool, last: Option<String> }
impl Default for Manage { fn default() -> Self { Manage { filter: Filter::default(), sort: Sort::Date, down: true, picked: HashSet::new(), sure: false, last: None } } }

fn kind(r: &Summary) -> usize { if r.search { 7 } else if r.status == "paused" { 5 } else { match r.result.as_ref().map(|x| x.worst.verdict.as_str()) { Some("perforated") => 1, Some("stopped") | Some("cracked") => 2, Some("deflected") => 3, _ => 6 } } }
fn busy(r: &Summary) -> bool { ["running", "queued"].contains(&r.status.as_str()) }
fn gap(r: &Summary) -> Option<f64> { let x = r.result.as_ref()?; if r.standoff <= 0. || x.worst.verdict == "perforated" { None } else { Some(r.standoff - x.worst.bulge - x.travel.max(0.)) } }
impl Filter {
    pub fn fits(&self, r: &Summary, now: f64) -> bool {
        let n = format!("{} {}", r.name, r.result.as_ref().map_or(r.status.as_str(), |x| verdict(&x.worst.verdict).0)).to_lowercase(); self.find.to_lowercase().split_whitespace().all(|w| n.contains(w))
            && match self.outcome { 0 => true, 4 => r.result.as_ref().and_then(|x| x.head.as_ref()).is_some_and(|h| h.touched), k => kind(r) == k } && (self.age == 0 || now - r.created > AGES[self.age].1) && r.bytes >= SIZES[self.size].1
    }
}
/// sorts in place; runs without the number asked for always come last
pub fn arrange(v: &mut [&Summary], by: Sort, down: bool) {
    let num = |r: &Summary| -> Option<f64> { let x = r.result.as_ref(); let hole = x.is_some_and(|x| x.worst.verdict == "perforated"); match by { Sort::Date => Some(r.created), Sort::Outcome => Some(kind(r) as f64), Sort::Bulge => x.filter(|_| !hole).map(|x| x.worst.bulge), Sort::Gap => gap(r), Sort::Left => x.filter(|_| hole).map(|x| x.worst.vr), Sort::Thick => Some(r.thick).filter(|t| *t > 0.), Sort::Weight => Some(r.areal).filter(|t| *t > 0.), Sort::Grid => Some(r.dx), Sort::Took => Some(r.wall).filter(|t| *t > 0.), Sort::Size => Some(r.bytes as f64), Sort::Name => None } };
    v.sort_by(|a, b| { let o = if by == Sort::Name { let k = |r: &Summary| r.name.trim_start_matches('.').to_lowercase(); let o = k(a).cmp(&k(b)); if down { o.reverse() } else { o } } else { match (num(a), num(b)) { (Some(x), Some(y)) => if down { y.total_cmp(&x) } else { x.total_cmp(&y) }, (Some(_), None) => std::cmp::Ordering::Less, (None, Some(_)) => std::cmp::Ordering::Greater, _ => std::cmp::Ordering::Equal } }; o.then(b.created.total_cmp(&a.created)) });
}
fn ago(s: f64) -> String { if s < 90. { "just now".into() } else if s < 5400. { format!("{:.0} min ago", s / 60.) } else if s < 129600. { format!("{:.0} h ago", s / 3600.) } else { format!("{:.0} days ago", s / 86400.) } }
fn now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() }

const COLS: [(&str, Sort, f32, &str); 11] = [("Run", Sort::Name, 380., ""), ("Outcome", Sort::Outcome, 150., ""), ("Bulge, mm", Sort::Bulge, 74., ""), ("Gap left, mm", Sort::Gap, 86., "Between the bulge and the head"), ("Speed left, m/s", Sort::Left, 100., ""), ("Thick, mm", Sort::Thick, 74., ""), ("kg/m²", Sort::Weight, 58., ""), ("Grid", Sort::Grid, 46., "mm"), ("Took", Sort::Took, 86., ""), ("Storage", Sort::Size, 70., ""), ("Made", Sort::Date, 88., "")];
fn combo(ui: &mut Ui, id: &str, w: f32, v: &mut usize, names: &[&str]) -> bool { let old = *v; ComboBox::from_id_salt(id).width(w).height(320.).selected_text(names[*v]).show_ui(ui, |ui| for (i, n) in names.iter().enumerate() { ui.selectable_value(v, i, *n); }); *v != old }

impl App {
    /// search and order for the list at the side
    pub(super) fn list_bar(&mut self, ui: &mut Ui) { ui.horizontal(|ui| { ui.add(TextEdit::singleline(&mut self.seek.find).hint_text("Search runs").desired_width((ui.available_width() - 158.).max(70.))); let names: Vec<&str> = ORDER.iter().map(|o| o.0).collect(); combo(ui, "order", 128., &mut self.order, &names); }); }
    pub(super) fn listed<'a>(&self, runs: &'a [Summary]) -> Vec<&'a Summary> { let t = now(); let mut v: Vec<&Summary> = runs.iter().filter(|r| !r.example && r.parent.is_none() && self.seek.fits(r, t)).collect(); let o = ORDER[self.order]; arrange(&mut v, o.1, o.2); v }
    /// Deletes runs with everything that belongs to them; those being calculated stay.
    fn remove(&mut self, ids: &[String]) { let kids: Vec<String> = self.store.runs.lock().unwrap().iter().filter(|c| c.parent.as_ref().is_some_and(|p| ids.contains(p))).map(|c| c.id.clone()).collect(); let mut bad = None; for k in kids.iter().chain(ids) { if self.cur.as_ref() == Some(k) { self.play = None; self.cur = None } if let Err(e) = self.store.delete(k) { bad = Some(e.to_string()) } }
        self.note = Some(match bad { Some(e) => (e, RED), None => (format!("Deleted {} run{}", ids.len(), if ids.len() == 1 { "" } else { "s" }), GREEN) }) }

    /// the table; false when it should close
    pub(super) fn manage(&mut self, ctx: &Context, s: &mut Manage) -> bool {
        let runs = self.store.runs.lock().unwrap().clone(); let t = now(); let own = runs.iter().filter(|r| !r.example && r.parent.is_none()).count(); let mut v: Vec<&Summary> = runs.iter().filter(|r| !r.example && r.parent.is_none() && s.filter.fits(r, t)).collect(); arrange(&mut v, s.sort, s.down);
        let picked: Vec<&Summary> = v.iter().copied().filter(|r| s.picked.contains(&r.id) && !busy(r)).collect(); let sum = |v: &[&Summary]| v.iter().map(|r| r.bytes).sum::<u64>(); let (mut keep, mut open, mut kill, mut clear) = (true, None, None, false); let wide: f32 = COLS.iter().map(|c| c.2).sum::<f32>() + 34.; let screen = ctx.screen_rect().size(); let wide_ = wide.min(screen.x - 60.);
        Window::new("Runs").collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0., 0.]).show(ctx, |ui| { ui.set_width(wide_);
            ui.horizontal(|ui| { let mut ch = ui.add(TextEdit::singleline(&mut s.filter.find).hint_text("Search, such as 9 mm ar500").desired_width(240.)).changed(); ch |= combo(ui, "outcome", 130., &mut s.filter.outcome, &OUTCOMES); ch |= combo(ui, "age", 140., &mut s.filter.age, &AGES.map(|a| a.0)); ch |= combo(ui, "size", 110., &mut s.filter.size, &SIZES.map(|a| a.0)); if ch { s.sure = false }
                if (!s.filter.find.is_empty() || s.filter.outcome + s.filter.age + s.filter.size > 0) && ui.button("Show all").clicked() { s.filter = Filter::default() } ui.with_layout(Layout::right_to_left(Align::Center), |ui| { if ui.button("Close").clicked() { keep = false } ui.label(dim(format!("{} of {own} runs, {}", v.len(), size(sum(&v))))); }); });
            ScrollArea::horizontal().show(ui, |ui| { ui.set_width(wide);
                // headings: click to sort, click again to turn the order around
                let (h, _) = ui.allocate_exact_size(vec2(wide, 26.), Sense::hover()); let mut all = !v.is_empty() && v.iter().filter(|r| !busy(r)).all(|r| s.picked.contains(&r.id)); if ui.put(Rect::from_min_size(h.min, vec2(26., 26.)), Checkbox::without_text(&mut all)).on_hover_text("Select all runs shown").changed() { s.sure = false; for r in v.iter().filter(|r| !busy(r)) { if all { s.picked.insert(r.id.clone()); } else { s.picked.remove(&r.id); } } }
                let mut x = h.left() + 30.; for (n, k, w, tip) in COLS { let r = Rect::from_min_size(pos2(x, h.top()), vec2(w, 26.)); let q = ui.interact(r, Id::new(("head", n)), Sense::click()); let on = s.sort == k; let c = if on || q.hovered() { TEXT } else { DIM }; let g = ui.painter().text(r.left_center(), Align2::LEFT_CENTER, n, FontId::new(12.5, FontFamily::Name("bold".into())), c); if on { let u = pos2(g.right() + 7., r.center().y); let d = if s.down { 3. } else { -3. }; ui.painter().add(Shape::convex_polygon(vec![u + vec2(-3.5, -d), u + vec2(3.5, -d), u + vec2(0., d)], c, Stroke::NONE)); }
                    if q.clicked() { if on { s.down = !s.down } else { s.sort = k; s.down = !matches!(k, Sort::Name | Sort::Outcome | Sort::Bulge | Sort::Weight | Sort::Thick) } } if !tip.is_empty() { q.on_hover_text(tip); } x += w }
                ui.separator(); ui.spacing_mut().item_spacing.y = 0.; let high = (screen.y - 300.).clamp(200., 620.);
                ScrollArea::vertical().max_height(high).min_scrolled_height(high).auto_shrink([false, false]).show_rows(ui, 27., v.len(), |ui, range| { if v.is_empty() { ui.label(dim(if own == 0 { "No runs yet." } else { "No run fits these filters." })); }
                    for i in range { let r = v[i]; let (q, row) = ui.allocate_exact_size(vec2(wide, 27.), Sense::click()); let mut on = s.picked.contains(&r.id); let cur = self.cur.as_ref() == Some(&r.id); if on || row.hovered() || cur || i % 2 == 1 { ui.painter().rect_filled(q, 3., if on { Color32::from_rgb(38, 62, 88) } else if row.hovered() { Color32::from_rgb(33, 40, 48) } else if cur { Color32::from_rgb(28, 42, 57) } else { Color32::from_rgb(24, 28, 34) }); }
                        let hit = ui.add_enabled_ui(!busy(r), |ui| ui.put(Rect::from_min_size(q.min, vec2(26., 27.)), Checkbox::without_text(&mut on)).changed()).inner; let mut x = q.left() + 30.; let mut link = false;
                        for (n, _, w, _) in COLS { let c = Rect::from_min_size(pos2(x, q.top()), vec2(w - 8., 27.)); x += w; let o = r.result.as_ref(); let hole = o.is_some_and(|x| x.worst.verdict == "perforated"); let (text, color) = match n {
                                "Run" => { let a = ui.interact(c, Id::new(("open", &r.id)), Sense::click()); let on = a.hovered(); link = a.on_hover_text(&r.name).on_hover_cursor(CursorIcon::PointingHand).clicked(); (r.name.clone(), if on { BLUE } else { TEXT }) }
                                "Outcome" => if let Some(l) = r.limit.as_ref().filter(|_| r.search) { (l.limit.map_or("Speed search".into(), |v| format!("Limit {v:.0} m/s")), TEXT) } else if let Some(x) = o { let q = verdict(&x.worst.verdict); (q.0.to_string(), q.1) } else { match r.status.as_str() { "running" => (format!("Calculating, {:.0}%", r.progress * 100.), BLUE), "queued" => ("Waiting".into(), BLUE), "paused" => ("Paused".into(), AMBER), "error" => ("Failed".into(), RED), "cancelled" => ("Cancelled".into(), DIM), _ => ("Interrupted".into(), DIM) } },
                                "Bulge, mm" => (o.filter(|_| !hole).map_or(String::new(), |x| f1(x.worst.bulge)), TEXT), "Gap left, mm" => gap(r).map_or((String::new(), DIM), |g| if g < 0. { ("none".into(), RED) } else { (f1(g), TEXT) }), "Speed left, m/s" => (o.filter(|_| hole).map_or(String::new(), |x| f0(x.worst.vr)), TEXT), "Thick, mm" => (if r.thick > 0. { number::show(r.thick, 2) } else { String::new() }, TEXT), "kg/m²" => (if r.areal > 0. { f1(r.areal) } else { String::new() }, TEXT), "Grid" => (format!("{}", r.dx), DIM), "Took" => (if r.wall > 0. { took(r.wall) } else { String::new() }, DIM), "Storage" => (size(r.bytes), TEXT), _ => (if r.created > 0. { ago(t - r.created) } else { String::new() }, DIM) };
                            let mut j = text::LayoutJob::simple_singleline(text, FontId::proportional(13.), color); j.wrap = text::TextWrapping::truncate_at_width(c.width()); let g = ui.painter().layout_job(j); ui.painter().galley(pos2(c.left(), c.center().y - g.size().y / 2.), g, color); }
                        if link { open = Some(r.id.clone()) } else if (hit || row.clicked()) && !busy(r) { s.sure = false; let add = !s.picked.contains(&r.id); let from = if ui.input(|i| i.modifiers.shift) { s.last.as_ref().and_then(|l| v.iter().position(|r| r.id == *l)) } else { None }.unwrap_or(i); for k in from.min(i)..=from.max(i) { if !busy(v[k]) { if add { s.picked.insert(v[k].id.clone()); } else { s.picked.remove(&v[k].id); } } } s.last = Some(r.id.clone()) } } }); });
            ui.add_space(6.); ui.separator(); ui.horizontal(|ui| { let n = picked.len(); let many = if n == 1 { "" } else { "s" };
                if s.sure && n > 0 { ui.label(RichText::new(format!("Delete {n} run{many} for good? This frees {} and can't be undone.", size(sum(&picked)))).color(RED)); if ui.add(Button::new(RichText::new(format!("Delete {n} run{many}")).color(BG)).fill(RED)).clicked() { kill = Some(picked.iter().map(|r| r.id.clone()).collect::<Vec<_>>()) } if ui.button("Keep them").clicked() { s.sure = false } return }
                if ui.add_enabled(n > 0, Button::new(if n > 0 { format!("Delete {n} selected, {}", size(sum(&picked))) } else { "Delete selected".into() })).clicked() { s.sure = true }
                let st: u64 = picked.iter().filter(|r| r.status == "done").map(|r| r.state).sum(); if st > 0 && ui.button(format!("Clear saved states, {}", size(st))).on_hover_text("Keeps the recordings and results. The runs can't be continued afterwards.").clicked() { clear = true } if n > 0 && ui.button("Select none").clicked() { s.picked.clear() }
                ui.label(dim(if n > 0 { format!("{n} selected") } else { "Click a row to select it, Shift-click for a range, or click a name to open the run.".into() })); });
        });
        if clear { for r in &picked { if r.status == "done" { self.store.forget(&r.id) } } } if let Some(k) = kill { s.picked.clear(); s.sure = false; self.remove(&k); if self.cur.is_none() && !self.setup { let first = self.store.runs.lock().unwrap().iter().find(|r| r.result.is_some()).map(|r| r.id.clone()); if let Some(i) = first { self.visit(&i) } } } if let Some(i) = open { self.visit(&i); keep = false } keep
    }
}

#[cfg(test)] mod tests {
    use super::*;
    fn run(name: &str, v: &str, bulge: f64, bytes: u64, created: f64) -> Summary { let mut o = Outcome::default(); o.worst.verdict = v.into(); o.worst.bulge = bulge; o.worst.vr = bulge; Summary { name: name.into(), result: (!v.is_empty()).then_some(o), bytes, created, status: "done".into(), ..Default::default() } }
    #[test] fn order_and_filters() {
        let r = [run("9 mm on AR500", "stopped", 6., 10 << 20, 5e5), run(".44 on steel", "perforated", 170., 600 << 20, 9e5), run("9 mm on UHMWPE", "stopped", 32., 90 << 20, 1e6), run("broken", "", 0., 0, 0.)]; let names = |s, d| { let mut v: Vec<&Summary> = r.iter().collect(); arrange(&mut v, s, d); v.iter().map(|r| r.name.clone()).collect::<Vec<_>>() };
        assert_eq!(names(Sort::Date, true)[0], "9 mm on UHMWPE"); assert_eq!(names(Sort::Bulge, false), ["9 mm on AR500", "9 mm on UHMWPE", ".44 on steel", "broken"]); assert_eq!(names(Sort::Name, false)[0], ".44 on steel"); assert_eq!(names(Sort::Size, true)[0], ".44 on steel");
        let hits = |f: Filter| r.iter().filter(|r| f.fits(r, 1e6 + 10.)).count(); assert_eq!(hits(Filter { find: "9 stopped".into(), ..Default::default() }), 2); assert_eq!(hits(Filter { outcome: 1, ..Default::default() }), 1); assert_eq!(hits(Filter { outcome: 6, ..Default::default() }), 1); assert_eq!(hits(Filter { size: 3, ..Default::default() }), 1); assert_eq!(hits(Filter { age: 2, ..Default::default() }), 3);
    }
}
