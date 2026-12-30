//! Pictures and videos: a page of their own, drawn off screen at high resolution. It shows the current view, the bullet cut open,
//! the armor with the live state of every layer, a timeline of events and, at the end, the result.
use super::*;
use crate::{export::Sink, live::{Kind as Stuff, Level, State, Zones}, player::Picture, record::{Frame as Rec, Meta}};
use eframe::glow::{self, HasContext};

/// what one pane shows: a recorded frame, or a mix of two for smooth slow motion
pub struct Shown { pub pic: Arc<Picture>, pub key: (String, usize), pub at: usize, pub f: Rec, /// pane number offset, so that the window and a film keep their pictures apart
    pub base: usize }

/// one picture of the film: simulated time, and how far the result has faded in
#[derive(Clone, Copy)] pub struct Cel { pub t: f64, pub end: f32, pub hold: u32 }
const FPS: f64 = 30.;
/// Times to show. The last part slows down to `last` times the speed, then the final picture stays for `stay` seconds, most of it with the result.
pub fn cels(end: f64, speed: f64, last: f64, stay: f64) -> Vec<Cel> {
    let slow = (end * 0.22).clamp(end.min(12.), 80.); let mut v = vec![]; let mut t = 0.; while t < end { v.push(Cel { t, end: 0., hold: 1 }); let k = ((end - t) / slow).min(1.); t += speed / FPS * (last + (1. - last) * k * k * (3. - 2. * k)) }
    let n = (stay * FPS).round() as u32; if n < 30 { v.push(Cel { t: end, end: 0., hold: n.max(1) }); return v } // too short to read a result
    v.push(Cel { t: end, end: 0., hold: 12 }); for i in 1..=10 { v.push(Cel { t: end, end: i as f32 / 10., hold: 1 }) } v.last_mut().unwrap().hold = n - 21; v
}
/// length of a video in seconds
pub fn length(c: &[Cel]) -> f64 { c.iter().map(|c| c.hold as f64).sum::<f64>() / FPS }

/// off-screen canvas; sizes in points, `ppp` pixels per point
struct Canvas { ctx: Context, painter: eframe::egui_glow::Painter, many: glow::Framebuffer, one: glow::Framebuffer, tex: glow::Texture, rb: glow::Renderbuffer, px: [i32; 2], ppp: f32 }
impl Canvas {
    fn new(gl: &Arc<glow::Context>, size: Vec2, ppp: f32) -> Result<Canvas, String> { unsafe {
        let ctx = Context::default(); style(&ctx); let painter = eframe::egui_glow::Painter::new(gl.clone(), "", None, false).map_err(|e| e.to_string())?; let px = [(size.x * ppp) as i32 & !1, (size.y * ppp) as i32 & !1]; let (many, one, tex, rb) = (gl.create_framebuffer()?, gl.create_framebuffer()?, gl.create_texture()?, gl.create_renderbuffer()?);
        gl.bind_renderbuffer(glow::RENDERBUFFER, Some(rb)); gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, 4, glow::RGBA8, px[0], px[1]); gl.bind_renderbuffer(glow::RENDERBUFFER, None); gl.bind_framebuffer(glow::FRAMEBUFFER, Some(many)); gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::RENDERBUFFER, Some(rb)); let a = gl.check_framebuffer_status(glow::FRAMEBUFFER);
        gl.active_texture(glow::TEXTURE0); gl.bind_texture(glow::TEXTURE_2D, Some(tex)); gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, px[0], px[1], 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None)); gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::NEAREST as i32); gl.bind_texture(glow::TEXTURE_2D, None); gl.bind_framebuffer(glow::FRAMEBUFFER, Some(one)); gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0);
        let b = gl.check_framebuffer_status(glow::FRAMEBUFFER); gl.bind_framebuffer(glow::FRAMEBUFFER, None); if a != glow::FRAMEBUFFER_COMPLETE || b != glow::FRAMEBUFFER_COMPLETE { return Err("The graphics card could not make a picture of this size".into()) } Ok(Canvas { ctx, painter, many, one, tex, rb, px, ppp })
    } }
    /// draws and reads back; rows from bottom to top, four bytes a pixel
    fn render(&mut self, gl: &glow::Context, draw: impl FnMut(&Context)) -> Vec<u8> { unsafe {
        let mut raw = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(self.px[0] as f32, self.px[1] as f32) / self.ppp)), ..Default::default() }; raw.viewports.entry(ViewportId::ROOT).or_default().native_pixels_per_point = Some(self.ppp);
        let out = self.ctx.run(raw, draw); let prims = self.ctx.tessellate(out.shapes, out.pixels_per_point); let [w, h] = self.px; gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.many)); gl.disable(glow::SCISSOR_TEST); gl.viewport(0, 0, w, h); gl.clear_color(0.047, 0.055, 0.067, 1.); gl.clear(glow::COLOR_BUFFER_BIT);
        self.painter.paint_and_update_textures([w as u32, h as u32], out.pixels_per_point, &prims, &out.textures_delta); gl.disable(glow::SCISSOR_TEST); gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(self.many)); gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(self.one)); gl.blit_framebuffer(0, 0, w, h, 0, 0, w, h, glow::COLOR_BUFFER_BIT, glow::NEAREST);
        let mut b = vec![0u8; w as usize * h as usize * 4]; gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.one)); gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1); gl.read_pixels(0, 0, w, h, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut b))); gl.bind_framebuffer(glow::FRAMEBUFFER, None); b
    } }
    fn free(&mut self, gl: &glow::Context) { unsafe { gl.delete_framebuffer(self.many); gl.delete_framebuffer(self.one); gl.delete_texture(self.tex); gl.delete_renderbuffer(self.rb) } self.painter.destroy() }
}

pub struct Film { pub path: PathBuf, id: String, canvas: Canvas, cels: Vec<Cel>, pub at: usize, frames: mpsc::Receiver<Result<(usize, Arc<Picture>), String>>, cur: Option<(usize, Arc<Picture>)>, next: Option<(usize, Arc<Picture>)>, out: Option<mpsc::SyncSender<(Vec<u8>, u32)>>, writer: Option<std::thread::JoinHandle<Result<(), String>>>, zones: Option<(usize, usize, Zones)>, bullets: Vec<(Bullet, f64, Option<TextureHandle>)>, cfg: Config, pub started: Instant }
impl Film {
    pub fn progress(&self) -> f32 { self.at as f32 / self.cels.len().max(1) as f32 }
    pub fn size(&self) -> [i32; 2] { self.canvas.px }
}

fn mix_frame(a: &Rec, b: &Rec, k: f64) -> Rec { let l = |x: f64, y: f64| x + (y - x) * k; Rec { t: l(a.t, b.t), v: l(a.v, b.v), vz: l(a.vz, b.vz), bulge: l(a.bulge, b.bulge), tip: l(a.tip, b.tip), dia: l(a.dia, b.dia), ke: l(a.ke, b.ke), kea: l(a.kea, b.kea), dent: l(a.dent, b.dent), eh: l(a.eh, b.eh), ..a.clone() } }
/// particles and x-ray between two recorded frames
fn mix(a: &Picture, b: &Picture, k: f32) -> Picture {
    use rayon::prelude::*; let w = (k * 256.) as u32; let v = 256 - w; let mut points = a.points.clone();
    points.par_chunks_mut(12 * 4096).zip(b.points.par_chunks(12 * 4096)).for_each(|(p, q)| for (p, q) in p.chunks_exact_mut(12).zip(q.chunks_exact(12)) { let g = |c: &[u8], i: usize| c[2 * i] as u32 | (c[2 * i + 1] as u32) << 8; if g(p, 0) == 65535 || g(q, 0) == 65535 { continue } for i in 0..3 { let m = ((g(p, i) * v + g(q, i) * w) >> 8) as u16; p[2 * i] = m as u8; p[2 * i + 1] = (m >> 8) as u8 } for i in 6..12 { p[i] = ((p[i] as u32 * v + q[i] as u32 * w) >> 8) as u8 } });
    let xray = if a.xray.len() == b.xray.len() { a.xray.par_iter().zip(&b.xray).map(|(p, q)| ((*p as u32 * v + *q as u32 * w) >> 8) as u16).collect() } else { a.xray.clone() }; Picture { stage: a.stage, points, xray }
}
fn paint(l: Level) -> Color32 { match l { Level::Calm => DIM, Level::Load => BLUE, Level::Bend => AMBER, Level::Break => Color32::from_rgb(255, 150, 80), Level::Gone => RED } }
fn bold(s: f32) -> FontId { FontId::new(s, FontFamily::Name("bold".into())) }

impl App {
    /// starts a video of the whole run, or takes a picture of the current moment
    pub(super) fn export(&mut self, video: bool) { if self.film.is_none() { if let Err(e) = self.film_start(video) { self.note = Some((e, RED)) } } }
    fn film_start(&mut self, video: bool) -> Result<(), String> {
        let (Some(p), Some(gl)) = (&mut self.play, self.gl.clone()) else { return Err("Nothing to save".into()) }; p.playing = false; let m = p.meta.clone(); let name = self.store.runs.lock().unwrap().iter().find(|r| r.id == p.id).map_or("run".into(), |r| r.name.clone()); let mut cfg = self.store.config(&p.id).ok_or("The run's settings are missing")?; cfg.normalize();
        // at least 860 lines for every pane, also with three above each other
        let rows = match self.view { View::Both => 2, View::Custom => match self.page.layout { Split::One | Split::Side => 1, Split::Rows => 3, _ => 2 }, _ => 1 }; let size = if rows == 3 { vec2(1440., 1500.) } else { vec2(1920., 1080.) };
        let cels = if video { cels(m.frames.last().unwrap().t, self.speed, ENDINGS[self.page.ending].1, self.page.result) } else { vec![Cel { t: m.frames[p.at].t, end: 0., hold: 1 }] }; let canvas = Canvas::new(&gl, size, 2.)?; let dir = self.user.parent().and_then(|d| d.parent()).unwrap_or(std::path::Path::new(".")).join("exports"); let (path, sink) = Sink::new(dir, &name, video, canvas.px.map(|v| v as usize), FPS).map_err(|e| e.to_string())?;
        let (tx, frames) = mpsc::sync_channel(5); let (d, stat, first, meta) = (p.folder().to_path_buf(), p.stat.clone(), if video { 0 } else { p.at }, m.clone()); let last = if video { m.frames.len() } else { p.at + 1 }; std::thread::spawn(move || for i in first..last { let r = Player::frame(&d, &meta, &stat, i).map(|f| (i, Arc::new(f))).map_err(|e| e.to_string()); if tx.send(r).is_err() { return } });
        let (out, rx) = mpsc::sync_channel::<(Vec<u8>, u32)>(3); let writer = std::thread::spawn(move || { let mut s = sink; for (b, n) in rx { s.add(&b, n).map_err(|e| e.to_string())? } s.finish().map_err(|e| e.to_string()) });
        let rho = |b: &Bullet| { let r = |k: &str| cfg.materials.get(k).or(self.lib.mat(k)).map_or(1., |m| m.get("rho")); b.length([r(&b.core), r(&b.jacket), r(if b.pen.is_empty() { &b.core } else { &b.pen })]).unwrap_or(b.d * 2.) };
        let bullets = cfg.shots.iter().map(|s| { let b = s.bullet.clone().unwrap_or(cfg.bullet.clone()); let l = rho(&b); let (w, h) = (900usize, 270usize); let c = |k: &str| cfg.materials.get(k).or(self.lib.mat(k)).map_or(Color32::GRAY, |m| rgb(m.rgb())); let pal = [Color32::TRANSPARENT, c(&b.core), c(&b.jacket), c(if b.pen.is_empty() { &b.core } else { &b.pen })];
            let px = (0..h).flat_map(|j| (0..w).map(move |i| (i, j))).map(|(i, j)| { let q = ((j as f64 + 0.5) / h as f64 * 2. - 1.) * b.d / 2.; let g = pal[b.region((1. - (i as f64 + 0.5) / w as f64) * l, q.abs(), l)]; let s = 1.12 - 0.5 * ((j as f32 + 0.5) / h as f32 - 0.3).abs(); if g.a() == 0 { g } else { Color32::from_rgb((g.r() as f32 * s).min(255.) as u8, (g.g() as f32 * s).min(255.) as u8, (g.b() as f32 * s).min(255.) as u8) } }).collect(); let t = canvas.ctx.load_texture("cut", ColorImage { size: [w, h], pixels: px }, TextureOptions::LINEAR); (b, l, Some(t)) }).collect();
        self.film = Some(Film { path, id: p.id.clone(), canvas, cels, at: 0, frames, cur: None, next: None, out: Some(out), writer: Some(writer), zones: None, bullets, cfg, started: Instant::now() }); Ok(())
    }
    /// draws the next few pictures; the window stays alive in between
    pub(super) fn film_step(&mut self, ctx: &Context) {
        let Some(mut film) = self.film.take() else { return }; ctx.request_repaint(); let t = Instant::now(); let mut res = Ok(true); while t.elapsed().as_millis() < 40 { res = self.film_one(&mut film); if !matches!(res, Ok(true)) { break } }
        match res { Ok(true) => { self.film = Some(film); return } Ok(false) => { film.out = None; let w = film.writer.take().unwrap(); if !w.is_finished() { film.writer = Some(w); self.film = Some(film); return } match w.join() { Ok(Ok(())) => self.note = Some((format!("Saved {}", film.path.display()), GREEN)), Ok(Err(e)) => self.note = Some((e, RED)), Err(_) => self.note = Some(("The video could not be written".into(), RED)) } } Err(e) => { self.film_stop(film); self.note = Some((e, RED)); return } }
        if let Some(gl) = &self.gl { film.canvas.free(gl) }
    }
    /// gives up on a film and removes the unfinished file
    pub(super) fn film_stop(&mut self, mut film: Film) { film.out = None; if let Some(w) = film.writer.take() { let _ = w.join(); } let _ = std::fs::remove_file(&film.path); if let Some(gl) = &self.gl { film.canvas.free(gl) } }
    fn film_one(&mut self, film: &mut Film) -> Result<bool, String> {
        let Some(&cel) = film.cels.get(film.at) else { return Ok(false) }; let (Some(p), Some(gl)) = (&self.play, self.gl.clone()) else { return Err("The run was closed before the video was finished".into()) }; if p.id != film.id { return Err("Another run was opened before the video was finished".into()) }
        let fr = &p.meta.frames; let i = (fr.partition_point(|q| q.t <= cel.t + 1e-6).max(1) - 1).min(fr.len() - 1); let pull = |film: &Film| film.frames.recv().map_err(|_| "The recording could not be read".to_string())?.map(Some);
        while film.cur.as_ref().is_none_or(|c| c.0 < i) { film.cur = match film.next.take() { Some(n) => Some(n), None => pull(film)? } } let more = film.cels.len() > 1 && i + 1 < fr.len(); if more && film.next.is_none() { film.next = pull(film)? }
        let (_, a) = film.cur.as_ref().unwrap(); let k = if more { ((cel.t - fr[i].t) / (fr[i + 1].t - fr[i].t).max(1e-9)).clamp(0., 1.) } else { 0. }; let b = film.next.as_ref().filter(|n| more && k > 0.02 && n.1.stage == a.stage && n.1.points.len() == a.points.len() && fr[i + 1].shot == fr[i].shot && fr[i + 1].t - fr[i].t < 20.);
        let shown = match b { Some(b) => Shown { pic: Arc::new(mix(a, &b.1, k as f32)), key: (film.id.clone(), 1 << 40 | film.at), at: i, f: mix_frame(&fr[i], &fr[i + 1], k), base: 8 }, None => Shown { pic: a.clone(), key: (film.id.clone(), i), at: i, f: fr[i].clone(), base: 8 } };
        let shot = shown.f.shot.max(1) - 1; if film.zones.as_ref().is_none_or(|z| (z.0, z.1) != (a.stage, shot)) { film.zones = Some((a.stage, shot, Zones::new(&p.meta, &p.stat[a.stage], shot))) } let zones = &film.zones.as_ref().unwrap().2; let states = zones.state(&shown.pic);
        let (bullets, cfg) = (&film.bullets, &film.cfg); let me = &*self; let px = film.canvas.render(&gl, |ctx| { CentralPanel::default().frame(Frame::new().fill(PANEL)).show(ctx, |ui| me.compose(ui, &shown, zones, &states, bullets, cfg, cel)); });
        film.at += 1; film.out.as_ref().unwrap().send((px, cel.hold)).map_err(|_| "The file could not be written; is the disk full?".to_string())?; Ok(true)
    }

    #[allow(clippy::too_many_arguments)]
    fn compose(&self, ui: &mut Ui, s: &Shown, zones: &Zones, states: &[Option<State>], bullets: &[(Bullet, f64, Option<TextureHandle>)], cfg: &Config, cel: Cel) {
        let Some(play) = &self.play else { return }; let m = &play.meta; let full = ui.ctx().screen_rect(); let side = 420.; let (top, low) = (56., 112.); let p = ui.painter().clone(); p.rect_filled(full, 0., PANEL);
        let scene = Rect::from_min_max(pos2(10., top), pos2(full.right() - side - 10., full.bottom() - low)); let name = self.store.runs.lock().unwrap().iter().find(|r| r.id == play.id).map_or(String::new(), |r| r.name.clone());
        let time = p.text(pos2(scene.right(), top / 2.), Align2::RIGHT_CENTER, format!("{:.0} µs", s.f.t), bold(26.), TEXT); let title = p.layout_job({ let long = p.layout_no_wrap(name.clone(), bold(19.), TEXT).size().x > time.left() - 40.; let mut j = text::LayoutJob::simple(name, bold(if long { 15. } else { 19. }), TEXT, time.left() - 40.); j.wrap.max_rows = 2; j }); p.galley(pos2(16., top / 2. - title.size().y / 2.), title, TEXT); p.text(pos2(full.right() - 18., top / 2.), Align2::RIGHT_CENTER, "Ballistics Lab", FontId::proportional(14.), DIM);
        // the view, as in the window
        p.rect_filled(scene, 0., EDGE); for (i, (r, q)) in self.panes(scene).iter().enumerate() { let g = match q.kind { Kind::Speed => 0, Kind::Bulge => 1, Kind::Energy => 2, _ => { self.pane(ui, *r, q, s, i); continue } }; let (t, ys, mark) = graph(g, m); ui.scope_builder(UiBuilder::new().max_rect(*r).id_salt(("graph", i)), |ui| { chart(ui, r.size(), t, &m.frames, &ys, mark, s.at); }); }
        let col = Rect::from_min_max(pos2(full.right() - side, top), pos2(full.right() - 10., full.bottom() - low)); let y = self.film_side(&p, col, s, zones, states, bullets, cfg) + 10.;
        // room left under the layers is used for graphs the view does not show yet
        let has: Vec<Kind> = self.panes(scene).iter().map(|q| q.1.kind).collect(); let left: Vec<usize> = [(Kind::Speed, 0), (Kind::Bulge, 1), (Kind::Energy, 2)].iter().filter(|k| !has.contains(&k.0)).map(|k| k.1).collect(); let n = (((col.bottom() - y) / 150.) as usize).min(left.len()).min(3); let h = ((col.bottom() - y) / n.max(1) as f32).min(230.);
        for (i, g) in left.into_iter().take(n).enumerate() { let (t, ys, mark) = graph(g, m); let r = Rect::from_min_size(pos2(col.left() + 4., col.bottom() - h * (n - i) as f32), vec2(col.width() - 8., h - 6.)); ui.scope_builder(UiBuilder::new().max_rect(r).id_salt(("side graph", i)), |ui| { chart(ui, r.size(), t, &m.frames, &ys, mark, s.at); }); }
        self.film_line(&p, Rect::from_min_max(pos2(10., full.bottom() - low + 8.), full.max - vec2(10., 10.)), s, m); if cel.end > 0. { self.film_result(ui.ctx(), scene, m, cel.end) }
    }
    #[allow(clippy::too_many_arguments)]
    fn film_side(&self, p: &egui::Painter, r: Rect, s: &Shown, zones: &Zones, states: &[Option<State>], bullets: &[(Bullet, f64, Option<TextureHandle>)], cfg: &Config) -> f32 {
        let m = &self.play.as_ref().unwrap().meta; let f = &s.f; let small = FontId::proportional(13.5); let shot = (f.shot.max(1) - 1).min(bullets.len() - 1); let (b, l, t) = &bullets[shot]; let (x0, x1) = (r.left() + 14., r.right() - 14.); let cut = |t: String, font: FontId, c: Color32, w: f32| { let mut j = text::LayoutJob::simple_singleline(t, font, c); j.wrap = text::TextWrapping::truncate_at_width(w); p.layout_job(j) };
        // bullet
        let a = Rect::from_min_size(r.min, vec2(r.width(), 236.)); p.rect_filled(a, 5., BG); p.text(a.min + vec2(14., 10.), Align2::LEFT_TOP, if bullets.len() > 1 { format!("Bullet of shot {}", shot + 1) } else { "Bullet".into() }, bold(15.), DIM); let g = cut(b.name.clone(), bold(17.), TEXT, a.width() - 28.); p.galley(a.min + vec2(14., 30.), g, TEXT);
        let w = (a.width() - 60.).min(82. * (*l / b.d) as f32); let h = w * (b.d / *l) as f32; let c = pos2(a.center().x, a.top() + 102.); if let Some(t) = t { p.image(t.id(), Rect::from_center_size(c, vec2(w, h)), Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), Color32::WHITE); }
        let v = b.volumes(*l); let mut parts = vec![]; let mat = |k: &str| cfg.materials.get(k).or(self.lib.mat(k)); let short = |k: &str| mat(k).map_or("?".into(), |q| q.name().split([',', '(']).next().unwrap().trim().to_string()); for (i, k) in [(2, &b.jacket), (1, &b.core), (3, &b.pen)] { if v[i] > 0.01 * (v[1] + v[2] + v[3]) && !k.is_empty() { parts.push((short(k), rgb(mat(k).map_or([0.5; 3], |q| q.rgb())))) } }
        let mut x = x0; let y = a.top() + 160.; for (n, c) in parts { let g = p.layout_no_wrap(n, small.clone(), TEXT); if x + g.size().x + 16. > x1 { break } p.rect_filled(Rect::from_min_size(pos2(x, y + 4.), vec2(10., 10.)), 2., c); let w = g.size().x; p.galley(pos2(x + 15., y), g, TEXT); x += w + 30. }
        let v0 = m.shots.get(shot).map(|q| q.v).filter(|v| *v > 0.).unwrap_or(m.frames[0].v); p.text(pos2(x0, a.top() + 184.), Align2::LEFT_TOP, format!("{:.2} mm wide, {:.1} mm long, {:.0} gr ({:.1} g)", b.d, l, b.mass / 0.0647989, b.mass), small.clone(), DIM); p.text(pos2(x0, a.top() + 205.), Align2::LEFT_TOP, format!("Fired at {v0:.0} m/s with {:.0} J{}", 0.5 * b.mass / 1000. * v0 * v0, m.shots.get(shot).filter(|q| q.angle > 0.).map_or(String::new(), |q| format!(", {:.0}° off square", q.angle))), small.clone(), DIM);
        // what the bullet does now
        let n = Rect::from_min_size(a.left_bottom() + vec2(0., 8.), vec2(r.width(), 104.)); p.rect_filled(n, 5., BG); let e0 = 0.5 * b.mass / 1000. * v0 * v0; let gone = f.lost > 0.5; let word = if f.shot == 0 && m.version > 0 { ("In flight", DIM) } else if f.vz < -15. { ("Bouncing back", AMBER) } else if !m.frames[..=s.at].iter().rev().take_while(|q| q.shot == f.shot).any(|q| q.tip >= 0.) { ("In flight", BLUE) } else if gone || f.tip < 0. { ("Broken up", RED) } else if f.v < 15. { ("Stopped", GREEN) } else if f.dia > 1.25 * b.d { ("Mushrooming", AMBER) } else { ("Penetrating", AMBER) };
        for (i, (a, v, c)) in [("Speed", format!("{:.0} m/s", f.v), TEXT), ("Energy left", format!("{:.0}%", (100. * f.ke / e0.max(1e-9)).min(100.)), TEXT), ("Bullet", word.0.to_string(), word.1)].into_iter().enumerate() { let x = x0 + [0., 118., 228.][i]; p.text(pos2(x, n.top() + 10.), Align2::LEFT_TOP, a, small.clone(), DIM); p.text(pos2(x, n.top() + 29.), Align2::LEFT_TOP, v, bold(20.), c); }
        let bar = Rect::from_min_max(pos2(x0, n.top() + 64.), pos2(x1, n.top() + 72.)); p.rect_filled(bar, 3., EDGE); p.rect_filled(bar.with_max_x(bar.left() + bar.width() * (f.v / v0.max(1e-9)).clamp(0., 1.) as f32), 3., BLUE); p.text(pos2(x0, n.top() + 79.), Align2::LEFT_TOP, format!("Back-face bulge {:.1} mm{}", f.bulge, if m.standoff > 0. { format!(", head at {} mm", m.standoff) } else { String::new() }), small.clone(), if m.standoff > 0. && f.bulge >= m.standoff { RED } else { TEXT });
        // armor: every layer with its thickness and its state
        let q = Rect::from_min_max(n.left_bottom() + vec2(0., 8.), r.max); p.rect_filled(q, 5., BG); let (t, _, _) = sums(&cfg.layers, &self.lib); p.text(q.min + vec2(14., 10.), Align2::LEFT_TOP, "Armor, front to back", bold(15.), DIM); p.text(pos2(x1, q.top() + 10.), Align2::RIGHT_TOP, thick(t), bold(15.), TEXT); p.text(pos2(x1, q.top() + 31.), Align2::RIGHT_TOP, format!("{:.1} kg/m²", m.areal), small.clone(), DIM);
        let na = zones.parts.iter().filter(|l| m.head.as_ref().is_none_or(|h| l.z0 < h.z - 1e-6)).count(); let total: f64 = zones.parts[..na].iter().map(|l| l.z1 - l.z0).sum(); let y0 = q.top() + 58.; let gap = if na < zones.parts.len() { 26. } else { 0. }; let row = ((q.bottom() - 10. - y0 - gap) / zones.parts.len().max(1) as f32).min(62.); let strip = 34.; let rows = row * na as f32; let mut z = y0;
        for (i, l) in zones.parts.iter().enumerate() {
            let mt = &m.materials[l.mat]; let head = i >= na; let y = y0 + row * i as f32 + if head { gap } else { 0. }; if i == na { p.text(pos2(x0, y - gap + 3.), Align2::LEFT_TOP, format!("Head, {} mm behind", number::show(m.standoff, 1)), bold(13.5), DIM); }
            // left: the stack to scale; right: one line per layer
            let hgt = if head { row - 6. } else { ((l.z1 - l.z0) / total.max(1e-9)) as f32 * rows }; let zy = if head { y } else { z }; let box_ = Rect::from_min_size(pos2(x0, zy), vec2(strip, (hgt - 1.).max(1.5))); p.rect_filled(box_, 1., rgb(mt.rgb())); if !head { z += hgt; p.line_segment([pos2(x0 + strip + 2., zy + hgt / 2.), pos2(x0 + strip + 14., y + row * 0.42)], Stroke::new(1f32, EDGE)); }
            let st = states.get(i).cloned().flatten().map(|s| { let skin = head && i == na; let flesh = head && !skin; if skin && f.deep > 0. { State { word: "Broken through", level: Level::Gone, ..s } } else if flesh { match s.level { Level::Break | Level::Gone => State { word: "Torn", level: Level::Break, ..s }, Level::Bend => State { word: "Pushed in", ..s }, _ => s } } else { s } });
            let tx = x0 + strip + 18.; let (word, c) = st.as_ref().map_or(("", DIM), |s| (s.word, paint(s.level))); let g = p.layout_no_wrap(word.into(), bold(14.), c); let gw = g.size().x; p.galley(pos2(x1 - gw, y + 2.), g, c); let n = cut(mt.name().split([',', '(']).next().unwrap().trim().into(), FontId::proportional(14.5), TEXT, x1 - gw - 10. - tx); p.galley(pos2(tx, y + 1.), n, TEXT);
            if row > 30. { let w = l.z1 - l.z0; let note = match &st { Some(s) if s.level >= Level::Break && s.broken >= 0.01 => format!("{:.0}% broken", s.broken * 100.), Some(s) if l.kind == Stuff::Metal && s.strain >= 0.005 && s.level > Level::Calm => if s.strain > 1. { "strain over 100%".into() } else { format!("strain {:.0}%", (s.strain * 100.).max(1.)) }, _ => String::new() }; p.text(pos2(tx, y + 20.), Align2::LEFT_TOP, format!("{} mm ({:.3} in)", number::show(w, 2), w / 25.4), FontId::proportional(12.5), DIM); p.text(pos2(x1, y + 20.), Align2::RIGHT_TOP, note, FontId::proportional(12.5), DIM); }
            if row > 44. { let k = Rect::from_min_max(pos2(tx, y + 39.), pos2(x1, y + 43.)); p.rect_filled(k, 2., EDGE); if let Some(s) = &st { p.rect_filled(k.with_max_x(k.left() + k.width() * if s.level == Level::Gone { 1. } else { s.broken.max((s.strain / 0.6).min(0.5) * (s.level >= Level::Bend) as u8 as f32).min(1.) }), 2., c); } }
        }
        y0 + row * zones.parts.len() as f32 + gap
    }
    /// all events along the run; what has happened is bright
    fn film_line(&self, p: &egui::Painter, r: Rect, s: &Shown, m: &Meta) {
        p.rect_filled(r, 5., BG); let end = m.frames.last().unwrap().t.max(1e-6); let q = Rect::from_min_max(r.min + vec2(24., 52.), r.max - vec2(24., 28.)); let x = |t: f64| q.left() + (t / end) as f32 * q.width(); let c = q.center().y; let f = FontId::proportional(12.5); p.rect_filled(Rect::from_min_max(pos2(q.left(), c - 4.), pos2(q.right(), c + 4.)), 3., EDGE);
        for k in 0..m.shots.len().min(3) { let Some(a) = m.frames.iter().find(|f| f.shot == k + 1) else { continue }; let b = m.frames.iter().rfind(|f| f.shot == k + 1).unwrap(); let e = b.t.min(s.f.t); if e > a.t { p.rect_filled(Rect::from_min_max(pos2(x(a.t), c - 4.), pos2(x(e), c + 4.)), 3., SHOT[k]); } }
        let st = [5., 10., 20., 50., 100., 200., 500., 1000., 2000.].into_iter().find(|s| q.width() as f64 / (end / s) >= 90.).unwrap_or(5000.); let mut t = 0.; while t <= end + 1e-9 { p.vline(x(t), Rangef::new(c + 6., c + 11.), Stroke::new(1f32, DIM)); p.text(pos2(x(t), c + 12.), Align2::CENTER_TOP, format!("{t:.0}{}", if t == 0. { " µs" } else { "" }), f.clone(), DIM); t += st }
        // names on three rows, so that events close together can still be read
        let mut free = [r.left(); 3]; for e in &self.marks { let on = e.t <= s.f.t + 1e-6; let g = if on { e.kind.color() } else { e.kind.color().gamma_multiply(0.35) }; let u = x(e.t); let l = p.layout_no_wrap(e.kind.short().into(), f.clone(), if on { TEXT } else { DIM.gamma_multiply(0.6) }); let w = l.size().x; let a = (u - w / 2.).clamp(r.left() + 6., r.right() - 6. - w); let row = (0..3).find(|&k| a > free[k] + 8.);
            if let Some(k) = row { let y = r.top() + 5. + 15. * (2 - k) as f32; p.vline(u, Rangef::new(y + 15., c), Stroke::new(1f32, g.gamma_multiply(0.6))); p.galley(pos2(a, y), l, TEXT); free[k] = a + w } let d = if on { 6. } else { 4.5 }; p.add(Shape::convex_polygon(vec![pos2(u, c - d), pos2(u + d, c), pos2(u, c + d), pos2(u - d, c)], g, Stroke::new(1f32, BG))); }
        let u = x(s.f.t); p.vline(u, Rangef::new(c - 13., c + 13.), Stroke::new(2.5f32, Color32::WHITE)); p.circle_filled(pos2(u, c), 6., Color32::WHITE);
    }
    fn film_result(&self, ctx: &Context, scene: Rect, m: &Meta, k: f32) {
        let Some(x) = &m.result else { return }; let w = &x.worst; let v = verdict(&w.verdict); let thr = w.verdict == "perforated"; let mut lines: Vec<(String, String, Color32)> = vec![]; let mut add = |a: &str, b: String, c: Color32| lines.push((a.into(), b, c));
        add("Impact", format!("{:.0} m/s, {:.0} J", w.v0, w.e0), TEXT); if x.shots.len() > 1 { for (i, s) in x.shots.iter().enumerate() { let q = verdict(&s.verdict); add(&format!("Shot {}", i + 1), if s.verdict == "perforated" { format!("{}, {:.0} m/s left", q.0, s.vr) } else { format!("{}, bulge {:.1} mm", q.0, s.bulge) }, q.1) } } else if thr { add("Speed left", format!("{:.0} m/s", w.vr), TEXT) } add("Largest bulge", format!("{:.1} mm", w.bulge), TEXT);
        if let Some(h) = &x.head { let (t, c) = head_text(h); add("Head", t, c) } else if m.standoff > 0. && !thr { let g = m.standoff - w.bulge - x.travel.max(0.); add("Gap to head", if g < 0. { "back face reaches it".into() } else { format!("{g:.1} mm to spare") }, if g < 0. { RED } else { GREEN }) }
        add("Used up in armor", format!("{:.0}% of the energy", x.energy.armor_work / w.e0.max(1e-9) * 100.), TEXT); add("Armor weight", format!("{:.1} kg/m²", m.areal), TEXT);
        let p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::new("result"))); let a = |c: Color32| c.gamma_multiply(k); let h = 74. + 30. * lines.len() as f32 + 34.; let r = Rect::from_center_size(scene.center() + vec2(0., 14. * (1. - k)), vec2(560., h)); p.rect_filled(scene, 0., Color32::from_black_alpha((95. * k) as u8)); p.rect(r, 10., Color32::from_rgba_unmultiplied(16, 20, 25, (242. * k) as u8), Stroke::new(1.5f32, a(v.1)), StrokeKind::Inside);
        let t = if x.shots.len() > 1 && thr { format!("{} of {} went through", x.shots.iter().filter(|s| s.verdict == "perforated").count(), x.shots.len()) } else { v.0.into() }; p.text(r.min + vec2(28., 20.), Align2::LEFT_TOP, t, bold(32.), a(v.1)); for (i, (n, t, c)) in lines.into_iter().enumerate() { let y = r.top() + 72. + 30. * i as f32; p.text(pos2(r.left() + 28., y), Align2::LEFT_TOP, n, FontId::proportional(17.), a(DIM)); p.text(pos2(r.left() + 210., y), Align2::LEFT_TOP, t, FontId::proportional(17.), a(c)); } p.text(r.left_bottom() + vec2(28., -14.), Align2::LEFT_BOTTOM, "Simulated. An estimate from a model, not a ballistic rating.", FontId::proportional(13.), a(DIM));
    }
}
/// what happened to the head, in a few words
pub fn head_text(h: &crate::record::HeadResult) -> (String, Color32) { if h.through { ("bullet went through it".into(), RED) } else if h.broken { (if h.depth > 0. { format!("skin broken, {:.0} mm deep", h.depth) } else { "skin broken by the armor".into() }, RED) } else if h.touched { (format!("pushed in {:.1} mm, skin intact", h.dent), AMBER) } else { ("not touched".into(), GREEN) } }

#[cfg(test)] mod tests {
    /// time never runs backwards, the end is reached, the last moments run slower, and the result stays as long as asked
    #[test] fn plan() {
        for (t, v) in [(150., 80.), (400., 80.), (30., 200.), (2000., 500.)] { for (last, stay) in [(1., 4.), (0.6, 0.), (0.35, 4.), (0.15, 10.)] {
            let c = super::cels(t, v, last, stay); let run = c.iter().filter(|c| c.t < t).count(); assert!(c.windows(2).all(|w| w[1].t >= w[0].t)); assert_eq!(c.last().unwrap().t, t); assert_eq!(c.last().unwrap().end, if stay >= 1. { 1. } else { 0. });
            assert!((super::length(&c[run..]) - stay).abs() < 0.04); if run > 20 { let (a, b) = (c[1].t - c[0].t, c[run - 1].t - c[run - 2].t); assert!(if last == 1. { (a - b).abs() < 1e-6 } else { b < (last + 0.15) * a }) }
        } }
    }
}
