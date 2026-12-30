//! The custom view: which panes are shown side by side, and what each one shows.
use eframe::egui::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)] pub enum Kind { Section, Solid, Xray, Speed, Bulge, Energy }
impl Kind {
    pub const ALL: [(Kind, &'static str); 6] = [(Kind::Section, "Section"), (Kind::Solid, "3D"), (Kind::Xray, "X-ray"), (Kind::Speed, "Speed graph"), (Kind::Bulge, "Bulge graph"), (Kind::Energy, "Energy graph")];
    pub fn name(self) -> &'static str { Kind::ALL.iter().find(|k| k.0 == self).unwrap().1 }
    /// drawn from particles, so it has colors and a cut
    pub fn body(self) -> bool { matches!(self, Kind::Section | Kind::Solid) }
}
/// what is drawn behind the simulation
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)] pub enum Back { Dark, Black, Gray, White, Studio, Grid, Blueprint, Paper, Custom }
impl Back {
    pub const ALL: [(Back, &'static str); 9] = [(Back::Dark, "Dark"), (Back::Black, "Black"), (Back::Gray, "Gray"), (Back::White, "White"), (Back::Studio, "Studio"), (Back::Grid, "Grid"), (Back::Blueprint, "Blueprint"), (Back::Paper, "Graph paper"), (Back::Custom, "Own color")];
    pub fn name(self) -> &'static str { Back::ALL.iter().find(|k| k.0 == self).unwrap().1 }
    pub fn grid(self) -> bool { matches!(self, Back::Grid | Back::Blueprint | Back::Paper) }
    /// color at the top, at the bottom, and of the lines
    pub fn colors(self, own: [u8; 3]) -> [[f32; 3]; 3] {
        let c = |a: [u8; 3]| a.map(|v| v as f32 / 255.); let dark = [0.047, 0.055, 0.067]; let one = |a: [u8; 3]| [c(a), c(a), c(a)];
        match self { Back::Dark => [dark; 3], Back::Black => one([0; 3]), Back::Gray => one([112, 117, 123]), Back::White => one([255; 3]), Back::Studio => [c([196, 202, 208]), c([92, 99, 107]), c([0; 3])], Back::Grid => [dark, dark, c([52, 62, 74])], Back::Blueprint => [c([22, 62, 112]), c([14, 44, 84]), c([92, 138, 190])], Back::Paper => [c([246, 245, 239]), c([246, 245, 239]), c([172, 196, 206])], Back::Custom => one(own) }
    }
}
pub const COLORS: [&str; 7] = ["Material", "Speed", "Stress", "Strain", "Heat", "Damage", "Pressure"];

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)] #[serde(default)] pub struct Pane { pub kind: Kind, pub color: i32, pub cut: usize, pub top: bool }
impl Default for Pane { fn default() -> Self { Pane { kind: Kind::Section, color: 0, cut: 0, top: false } } }

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)] pub enum Layout { One, Stacked, Side, Large, Rows, Four }
impl Layout {
    pub const ALL: [(Layout, &'static str, usize); 6] = [(Layout::Stacked, "2, one above the other", 2), (Layout::Side, "2, side by side", 2), (Layout::Large, "3, one large", 3), (Layout::Rows, "3, one above the other", 3), (Layout::Four, "4", 4), (Layout::One, "1", 1)];
    pub fn count(self) -> usize { Layout::ALL.iter().find(|k| k.0 == self).unwrap().2 }
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)] #[serde(default)] pub struct Page { pub layout: Layout, pub panes: Vec<Pane>, pub back: Back, pub own: [u8; 3], /// how videos end: which of `ENDINGS`, and how long the result stays, s
    pub ending: usize, pub result: f64 }
/// name, and speed at the end as a share of the playback speed
pub const ENDINGS: [(&str, f64); 4] = [("Off", 1.), ("A little", 0.6), ("Normal", 0.35), ("A lot", 0.15)];
impl Default for Page { fn default() -> Self { let p = |kind, color| Pane { kind, color, ..Default::default() }; Page { back: Back::Dark, own: [38, 70, 60], ending: 2, result: 4., layout: Layout::Stacked, panes: vec![p(Kind::Section, 1), p(Kind::Section, 5), p(Kind::Xray, 0), p(Kind::Solid, 0)] } } }
impl Page {
    pub fn load(p: &std::path::Path) -> Page { let mut q: Page = std::fs::read(p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default(); for d in Page::default().panes.into_iter().skip(q.panes.len()) { q.panes.push(d) } for c in &mut q.panes { c.color = c.color.clamp(0, COLORS.len() as i32 - 1); c.cut = c.cut.min(2) } q.ending = q.ending.min(ENDINGS.len() - 1); q.result = q.result.clamp(0., 30.); q }
    pub fn save(&self, p: &std::path::Path) { if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); } let _ = std::fs::write(p, serde_json::to_vec_pretty(self).unwrap()); }
    pub fn shown(&self) -> &[Pane] { &self.panes[..self.layout.count()] }
    pub fn rects(&self, a: Rect) -> Vec<Rect> {
        let g = 3f32; let cols = |a: Rect, f: f32| { let x = a.left() + (a.width() - g) * f; [a.with_max_x(x.round()), a.with_min_x((x + g).round())] }; let rows = |a: Rect, n: usize| -> Vec<Rect> { let h = (a.height() - g * (n - 1) as f32) / n as f32; (0..n).map(|i| Rect::from_min_size(pos2(a.left(), (a.top() + (h + g) * i as f32).round()), vec2(a.width(), h.floor()))).collect() };
        match self.layout { Layout::One => vec![a], Layout::Stacked => rows(a, 2), Layout::Side => cols(a, 0.5).to_vec(), Layout::Rows => rows(a, 3), Layout::Large => { let [l, r] = cols(a, 0.62); let mut v = vec![l]; v.extend(rows(r, 2)); v } Layout::Four => rows(a, 2).into_iter().flat_map(|r| cols(r, 0.5)).collect() }
    }
}
