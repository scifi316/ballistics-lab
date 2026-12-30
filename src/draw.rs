//! OpenGL drawing of particles (section and 3D) and of the x-ray.
use crate::player::{Picture, Static};
use eframe::glow::{self, HasContext};
use std::sync::Arc;

const RAMP: &str = "vec3 ramp(float t){t=clamp(t,0.,1.);vec3 a=vec3(.10,.13,.28),b=vec3(.13,.45,.62),c=vec3(.35,.75,.52),d=vec3(.96,.82,.30),e=vec3(.93,.34,.20);t*=4.;return t<1.?mix(a,b,t):t<2.?mix(b,c,t-1.):t<3.?mix(c,d,t-2.):mix(d,e,t-3.);}";
pub const RAMP_RGB: [[u8; 3]; 5] = [[26, 33, 71], [33, 115, 158], [89, 191, 133], [245, 209, 77], [237, 87, 51]];
const VS: &str = "layout(location=0) in vec3 p;layout(location=1) in vec4 a;layout(location=2) in vec2 b;layout(location=3) in uint cls;layout(location=4) in uint tag;layout(location=5) in uint size;
uniform vec3 ext;uniform vec2 sym,mir;uniform int mode,cm,top;uniform uint sel,hide,cube;uniform vec4 sec;uniform mat4 mvp;uniform float ps,cut,open;uniform vec3 mc[32];out vec3 col;flat out int lit;flat out float asp;
void main(){vec3 q=p*65535./65534.*ext;float X=(q.x-sym.x)*mir.x,Y=(q.y-sym.y)*mir.y;bool gone=p.x>.99999||((hide>>cls)&1u)!=0u;float w=float(size)/16.;asp=((cube>>cls)&1u)!=0u?1.:1./w;lit=mode;
 if(mode==0){if(gone||(tag&sel)==0u){gl_Position=vec4(9.);col=vec3(0);return;}float A=top==1?Y:X;gl_Position=vec4((q.z-sec.x)*sec.z,(A-sec.y)*sec.w,(tag&64u)!=0u?-.1:.1,1.);gl_PointSize=ps*w;}
 else{if(gone||((top==1?X:Y)>cut&&fract(sin(float(gl_VertexID)*12.9898)*43758.5453)<=open)){gl_Position=vec4(9.);col=vec3(0);return;}gl_Position=mvp*vec4(q.z,Y,X,1.);gl_PointSize=ps*w/gl_Position.w;}
 vec3 m=mc[cls];float t=cm==1?a.x*255./200.:cm==2?a.y:cm==3?a.z:cm==4?a.w:cm==5?b.x:b.y;col=cm==0?mix(m,m*.55,b.x*.5):ramp(t);}";
const FS: &str = "in vec3 col;flat in int lit;flat in float asp;out vec4 o;void main(){vec2 c=gl_PointCoord*2.-1.;float s=1.;if(lit==0&&abs(c.x)>asp*1.05)discard;if(lit==1){float r=dot(c,c);if(r>1.)discard;s=.55+.45*dot(normalize(vec3(c.x,-c.y,sqrt(1.-r))),normalize(vec3(-.4,.7,.6)));}o=vec4(col*s,1.);}";
const XV: &str = "out vec2 uv;uniform vec4 r;void main(){vec2 p=vec2(gl_VertexID&1,gl_VertexID>>1);uv=r.xy+p*r.zw;gl_Position=vec4(p*2.-1.,0.,1.);}";
const XF: &str = "in vec2 uv;out vec4 o;uniform sampler2DArray t;uniform int nm;uniform float k[32];void main(){float a=0.;if(uv.x>=0.&&uv.x<=1.&&uv.y>=0.&&uv.y<=1.)for(int i=0;i<nm;i++){float v=texture(t,vec3(uv,float(i))).r;a+=k[i]*v*v*40.;}float I=exp(-a);float n=fract(sin(dot(gl_FragCoord.xy,vec2(12.98,78.23)))*43758.5)-.5;float v=pow(1.-I,.85)+n*.018;o=vec4(vec3(.03,.045,.06)+v*vec3(.86,.95,1.),1.);}";

const SV: &str = "layout(location=0) in vec3 p;layout(location=1) in vec3 n;layout(location=2) in vec4 c;layout(location=3) in float g;uniform mat4 mvp;uniform vec3 off[4];out vec4 col;out vec3 nn;void main(){col=c;nn=n;gl_Position=mvp*vec4(p+off[int(g+.5)],1.);}";
const SF: &str = "in vec4 col;in vec3 nn;uniform vec3 light;uniform float fade;out vec4 o;void main(){if(fract(sin(dot(floor(gl_FragCoord.xy/2.),vec2(12.98,78.23)))*43758.5)<fade)discard;float l=length(nn);float s=l<.5?1.:.42+.58*abs(dot(nn/l,light));o=vec4(col.rgb*s,1.);}";
const BV: &str = "out vec2 uv;void main(){vec2 q=vec2(gl_VertexID&1,gl_VertexID>>1);uv=q*2.-1.;gl_Position=vec4(uv,0.,1.);}";
const BF: &str = "in vec2 uv;out vec4 o;uniform vec3 top,bot,line;uniform int grid;uniform vec4 sec;uniform mat4 inv;uniform float ground;float ln(vec2 p,float s){vec2 q=p/s;vec2 g=abs(fract(q-.5)-.5)/max(fwidth(q),vec2(1e-6));return 1.-min(min(g.x,g.y),1.);}
void main(){vec3 c=mix(bot,top,uv.y*.5+.5);vec2 p=vec2(0.);float k=0.;if(grid==1){p=sec.xy+uv/sec.zw;k=1.;}if(grid==2){vec4 n=inv*vec4(uv,-1.,1.),f=inv*vec4(uv,1.,1.);vec3 a=n.xyz/n.w,b=f.xyz/f.w;float d=b.y-a.y,t=(ground-a.y)/(abs(d)<1e-6?1e-6:d);p=mix(a,b,clamp(t,0.,1.)).xz;k=t>0.&&t<1.&&a.y>ground?exp(-dot(p,p)/90000.):0.;}
 if(grid>0)c=mix(c,line,k*max(ln(p,10.)*.45,ln(p,50.)));o=vec4(c,1.);}";
const CF: &str = "in vec2 uv;out vec4 o;uniform sampler2D t;void main(){o=vec4(texture(t,uv*.5+.5).rgb,1.);}";
/// what is behind everything: colors at top, bottom and of the lines; lines every 10 mm, as a wall behind a section or as the ground in 3D
#[derive(Clone, Default)]
pub struct Backdrop { pub colors: [[f32; 3]; 3], pub grid: bool, pub ground: f32 }

/// solid bodies; `fade` 0 = solid, 1 = gone
#[derive(Clone)]
pub struct Solids { pub body: Arc<crate::scene::Bodies>, pub mvp: [f32; 16], pub off: [[f32; 3]; 4], pub light: [f32; 3], pub fade: f32, pub back: Option<Backdrop> }

#[derive(Clone)]
pub struct Points { pub frame: Arc<Picture>, pub stat: Arc<Static>, pub key: (String, usize), pub ext: [f32; 3], pub sym: [f32; 2], pub mirrors: Vec<[f32; 2]>, pub d3: bool, pub color: i32, pub top: bool, pub sel: u32, pub sec: [f32; 4], pub mvp: [f32; 16], pub ps: f32, pub cut: f32, /// share of the cut-away part that is hidden
    pub open: f32, pub mats: Vec<[f32; 3]>, pub back: Backdrop, /// place of zero of the grid along the flight path
    pub zero: f32, /// materials that are not drawn, one bit each
    pub hide: u32, /// materials with particles as deep as they are wide: the head
    pub cube: u32 }
#[derive(Clone)]
pub struct XrayView { pub frame: Arc<Picture>, pub key: (String, usize), pub w: usize, pub h: usize, pub nm: usize, pub r: [f32; 4], pub k: Vec<f32> }

/// A finished picture of one pane. The window redraws many times a second, also while the card is calculating, and drawing
/// millions of particles again each time took up to half of its time.
struct Kept { size: (i32, i32), key: u64, many: glow::Framebuffer, one: glow::Framebuffer, tex: glow::Texture, rb: [glow::Renderbuffer; 2] }
/// what a picture depends on
pub struct Sum(std::collections::hash_map::DefaultHasher);
impl Sum { fn new() -> Sum { Sum(Default::default()) } fn add(mut self, v: impl std::hash::Hash) -> Sum { v.hash(&mut self.0); self } fn floats(self, v: &[f32]) -> Sum { self.add(bytemuck::cast_slice::<f32, u8>(v)) } fn end(self) -> u64 { std::hash::Hasher::finish(&self.0) } }
impl Backdrop { fn sum(&self, s: Sum) -> Sum { s.floats(self.colors.as_flattened()).add(self.grid).floats(&[self.ground]) } }
impl Points { fn sum(&self) -> u64 { let s = Sum::new().add(1u8).add(&self.key).add((self.d3, self.color, self.top, self.sel, self.hide, self.cube)).floats(&self.ext).floats(&self.sym).floats(self.mirrors.as_flattened()).floats(&self.sec).floats(&self.mvp).floats(&[self.ps, self.cut, self.open, self.zero]).floats(self.mats.as_flattened()); self.back.sum(s).end() } }
impl XrayView { fn sum(&self) -> u64 { Sum::new().add(2u8).add(&self.key).add((self.w, self.h, self.nm)).floats(&self.r).floats(&self.k).end() } }
pub enum Scene { Points(Points), Xray(XrayView) }

pub struct Painter { cp: glow::Program, kept: Vec<Option<Kept>>, bp: glow::Program, pp: glow::Program, xp: glow::Program, vao: glow::VertexArray, xvao: glow::VertexArray, vb: glow::Buffer, sb: glow::Buffer, tex: glow::Texture, up: Option<(String, usize)>, ust: Option<(String, usize)>, xup: Option<(String, usize)>, n: i32, sp: glow::Program, sv: [(glow::VertexArray, glow::Buffer); 2], skey: u64 }
impl Painter {
    pub fn new(gl: &glow::Context) -> Result<Painter, String> { unsafe {
        let prog = |v: &str, f: &str| -> Result<glow::Program, String> { let p = gl.create_program()?; for (t, s) in [(glow::VERTEX_SHADER, v), (glow::FRAGMENT_SHADER, f)] { let o = gl.create_shader(t)?; gl.shader_source(o, &format!("#version 330 core\n{s}")); gl.compile_shader(o); if !gl.get_shader_compile_status(o) { return Err(gl.get_shader_info_log(o)) } gl.attach_shader(p, o) } gl.link_program(p); if gl.get_program_link_status(p) { Ok(p) } else { Err(gl.get_program_info_log(p)) } };
        Ok(Painter { cp: prog(BV, CF)?, kept: vec![], bp: prog(BV, BF)?, pp: prog(&VS.replacen("void main", &format!("{RAMP}\nvoid main"), 1), FS)?, xp: prog(XV, XF)?, vao: gl.create_vertex_array()?, xvao: gl.create_vertex_array()?, vb: gl.create_buffer()?, sb: gl.create_buffer()?, tex: gl.create_texture()?, up: None, ust: None, xup: None, n: 0, sp: prog(SV, SF)?, sv: [(gl.create_vertex_array()?, gl.create_buffer()?), (gl.create_vertex_array()?, gl.create_buffer()?)], skey: 0 })
    } }
    /// Shows a pane, drawing it anew only if something in it has changed. `slot` is the pane's number, `view` its place in pixels.
    pub fn show(&mut self, gl: &glow::Context, scene: &Scene, slot: usize, view: [i32; 4]) { unsafe {
        let screen = std::num::NonZeroU32::new(gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING) as u32).map(glow::NativeFramebuffer); // the window, or the canvas of a film
        let [x, y, w, h] = view; let key = match scene { Scene::Points(s) => s.sum(), Scene::Xray(s) => s.sum() }; while self.kept.len() <= slot { self.kept.push(None) }
        if self.kept[slot].as_ref().is_some_and(|k| k.size != (w, h)) { let k = self.kept[slot].take().unwrap(); gl.delete_framebuffer(k.many); gl.delete_framebuffer(k.one); gl.delete_texture(k.tex); for r in k.rb { gl.delete_renderbuffer(r) } }
        if self.kept[slot].is_none() { match Self::keep(gl, w, h) { Ok(k) => self.kept[slot] = Some(k), Err(e) => { eprintln!("{e}"); gl.bind_framebuffer(glow::FRAMEBUFFER, screen); return self.draw(gl, scene) } } }
        let (many, one, tex, old) = { let k = self.kept[slot].as_ref().unwrap(); (k.many, k.one, k.tex, k.key) };
        if old != key {
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(many)); gl.disable(glow::SCISSOR_TEST); gl.viewport(0, 0, w, h); self.draw(gl, scene);
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(many)); gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(one)); gl.blit_framebuffer(0, 0, w, h, 0, 0, w, h, glow::COLOR_BUFFER_BIT, glow::NEAREST);
            gl.bind_framebuffer(glow::FRAMEBUFFER, screen); gl.viewport(x, y, w, h); gl.enable(glow::SCISSOR_TEST); self.kept[slot].as_mut().unwrap().key = key
        }
        gl.disable(glow::BLEND); gl.disable(glow::DEPTH_TEST); gl.use_program(Some(self.cp)); gl.bind_vertex_array(Some(self.xvao)); gl.active_texture(glow::TEXTURE0); gl.bind_texture(glow::TEXTURE_2D, Some(tex)); gl.uniform_1_i32(gl.get_uniform_location(self.cp, "t").as_ref(), 0); gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4); gl.bind_texture(glow::TEXTURE_2D, None); gl.bind_vertex_array(None); gl.enable(glow::BLEND)
    } }
    pub fn draw(&mut self, gl: &glow::Context, scene: &Scene) { match scene { Scene::Points(s) => self.points(gl, s), Scene::Xray(s) => self.xray(gl, s) } }
    unsafe fn keep(gl: &glow::Context, w: i32, h: i32) -> Result<Kept, String> { unsafe {
        let (many, one, tex, rb) = (gl.create_framebuffer()?, gl.create_framebuffer()?, gl.create_texture()?, [gl.create_renderbuffer()?, gl.create_renderbuffer()?]);
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(many)); for (r, f, a) in [(rb[0], glow::RGBA8, glow::COLOR_ATTACHMENT0), (rb[1], glow::DEPTH_COMPONENT24, glow::DEPTH_ATTACHMENT)] { gl.bind_renderbuffer(glow::RENDERBUFFER, Some(r)); gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, 4, f, w, h); gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, a, glow::RENDERBUFFER, Some(r)) } gl.bind_renderbuffer(glow::RENDERBUFFER, None); let a = gl.check_framebuffer_status(glow::FRAMEBUFFER);
        gl.active_texture(glow::TEXTURE0); gl.bind_texture(glow::TEXTURE_2D, Some(tex)); gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None)); for p in [glow::TEXTURE_MIN_FILTER, glow::TEXTURE_MAG_FILTER] { gl.tex_parameter_i32(glow::TEXTURE_2D, p, glow::NEAREST as i32) } gl.bind_texture(glow::TEXTURE_2D, None);
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(one)); gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0); if a != glow::FRAMEBUFFER_COMPLETE || gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE { return Err("no picture store".into()) } Ok(Kept { size: (w, h), key: 0, many, one, tex, rb })
    } }
    fn backdrop(&self, gl: &glow::Context, b: &Backdrop, d3: bool, sec: [f32; 4], mvp: &[f32; 16]) { unsafe {
        let c = b.colors[0]; gl.clear_color(c[0], c[1], c[2], 1.0); gl.depth_mask(true); gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT); if !b.grid && b.colors[0] == b.colors[1] { return }
        gl.disable(glow::BLEND); gl.disable(glow::DEPTH_TEST); gl.use_program(Some(self.bp)); gl.bind_vertex_array(Some(self.xvao)); let u = |n: &str| gl.get_uniform_location(self.bp, n); for (n, c) in ["top", "bot", "line"].iter().zip(&b.colors) { gl.uniform_3_f32_slice(u(n).as_ref(), c) }
        gl.uniform_1_i32(u("grid").as_ref(), if !b.grid { 0 } else if d3 { 2 } else { 1 }); gl.uniform_4_f32_slice(u("sec").as_ref(), &sec); gl.uniform_matrix_4_f32_slice(u("inv").as_ref(), false, &inverse(mvp)); gl.uniform_1_f32(u("ground").as_ref(), b.ground); gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4); gl.bind_vertex_array(None)
    } }
    pub fn points(&mut self, gl: &glow::Context, s: &Points) { unsafe {
        self.backdrop(gl, &s.back, s.d3, [s.sec[0] - s.zero, s.sec[1], s.sec[2], s.sec[3]], &s.mvp); gl.enable(glow::DEPTH_TEST); gl.depth_func(glow::LESS); gl.disable(glow::BLEND); gl.enable(glow::PROGRAM_POINT_SIZE); gl.use_program(Some(self.pp)); gl.bind_vertex_array(Some(self.vao));
        let sk = (s.key.0.clone(), s.frame.stage); if self.ust.as_ref() != Some(&sk) { let t = &s.stat; let n = t.n as i32; gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.sb)); gl.buffer_data_size(glow::ARRAY_BUFFER, 3 * n, glow::STATIC_DRAW); for (i, a) in [&t.mat, &t.tag, &t.size].iter().enumerate() { gl.buffer_sub_data_u8_slice(glow::ARRAY_BUFFER, i as i32 * n, a); gl.vertex_attrib_pointer_i32(3 + i as u32, 1, glow::UNSIGNED_BYTE, 0, i as i32 * n) }
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vb)); gl.vertex_attrib_pointer_f32(0, 3, glow::UNSIGNED_SHORT, true, 12, 0); gl.vertex_attrib_pointer_f32(1, 4, glow::UNSIGNED_BYTE, true, 12, 6); gl.vertex_attrib_pointer_f32(2, 2, glow::UNSIGNED_BYTE, true, 12, 10); for i in 0..6 { gl.enable_vertex_attrib_array(i) } self.n = n; self.ust = Some(sk) }
        if self.up.as_ref() != Some(&s.key) { gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vb)); gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &s.frame.points, glow::STREAM_DRAW); self.up = Some(s.key.clone()) }
        let u = |n: &str| gl.get_uniform_location(self.pp, n); gl.uniform_3_f32_slice(u("ext").as_ref(), &s.ext); gl.uniform_2_f32_slice(u("sym").as_ref(), &s.sym); gl.uniform_1_i32(u("mode").as_ref(), s.d3 as i32); gl.uniform_1_i32(u("cm").as_ref(), s.color); gl.uniform_1_i32(u("top").as_ref(), s.top as i32); gl.uniform_1_u32(u("sel").as_ref(), s.sel); gl.uniform_1_u32(u("hide").as_ref(), s.hide); gl.uniform_1_u32(u("cube").as_ref(), s.cube);
        gl.uniform_4_f32_slice(u("sec").as_ref(), &s.sec); gl.uniform_matrix_4_f32_slice(u("mvp").as_ref(), false, &s.mvp); gl.uniform_1_f32(u("ps").as_ref(), s.ps); gl.uniform_1_f32(u("cut").as_ref(), s.cut); gl.uniform_1_f32(u("open").as_ref(), s.open); let mut m = [0f32; 96]; for (i, c) in s.mats.iter().take(32).enumerate() { m[3 * i..3 * i + 3].copy_from_slice(c) } gl.uniform_3_f32_slice(u("mc").as_ref(), &m);
        for q in &s.mirrors { gl.uniform_2_f32_slice(u("mir").as_ref(), q); gl.draw_arrays(glow::POINTS, 0, self.n) } gl.bind_vertex_array(None); gl.disable(glow::DEPTH_TEST); gl.enable(glow::BLEND); gl.disable(glow::PROGRAM_POINT_SIZE)
    } }
    pub fn solids(&mut self, gl: &glow::Context, s: &Solids) { unsafe {
        if let Some(b) = &s.back { self.backdrop(gl, b, true, [0.; 4], &s.mvp) } gl.enable(glow::DEPTH_TEST); gl.depth_func(glow::LEQUAL); gl.disable(glow::BLEND); gl.use_program(Some(self.sp));
        if self.skey != s.body.key { self.skey = s.body.key; for (k, d) in [&s.body.tris, &s.body.lines].iter().enumerate() { gl.bind_vertex_array(Some(self.sv[k].0)); gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.sv[k].1)); gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytemuck::cast_slice(d), glow::DYNAMIC_DRAW); for (i, (n, o)) in [(3, 0), (3, 12), (4, 24), (1, 40)].into_iter().enumerate() { gl.vertex_attrib_pointer_f32(i as u32, n, glow::FLOAT, false, 44, o); gl.enable_vertex_attrib_array(i as u32) } } }
        let u = |n: &str| gl.get_uniform_location(self.sp, n); gl.uniform_matrix_4_f32_slice(u("mvp").as_ref(), false, &s.mvp); gl.uniform_3_f32_slice(u("off").as_ref(), s.off.as_flattened()); gl.uniform_3_f32_slice(u("light").as_ref(), &s.light); gl.uniform_1_f32(u("fade").as_ref(), s.fade);
        gl.enable(glow::POLYGON_OFFSET_FILL); gl.polygon_offset(1.0, 1.0); gl.bind_vertex_array(Some(self.sv[0].0)); gl.draw_arrays(glow::TRIANGLES, 0, (s.body.tris.len() / 11) as i32); gl.disable(glow::POLYGON_OFFSET_FILL); gl.bind_vertex_array(Some(self.sv[1].0)); gl.draw_arrays(glow::LINES, 0, (s.body.lines.len() / 11) as i32); gl.bind_vertex_array(None); gl.disable(glow::DEPTH_TEST); gl.enable(glow::BLEND)
    } }
    pub fn xray(&mut self, gl: &glow::Context, s: &XrayView) { unsafe {
        gl.disable(glow::BLEND); gl.disable(glow::DEPTH_TEST); gl.use_program(Some(self.xp)); gl.bind_vertex_array(Some(self.xvao)); gl.active_texture(glow::TEXTURE0); gl.bind_texture(glow::TEXTURE_2D_ARRAY, Some(self.tex));
        if self.xup.as_ref() != Some(&s.key) { gl.bind_buffer(glow::PIXEL_UNPACK_BUFFER, None); gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1); gl.tex_image_3d(glow::TEXTURE_2D_ARRAY, 0, glow::R16 as i32, s.h as i32, s.w as i32, s.nm as i32, 0, glow::RED, glow::UNSIGNED_SHORT, glow::PixelUnpackData::Slice(Some(bytemuck::cast_slice(&s.frame.xray)))); for (p, v) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE), (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE)] { gl.tex_parameter_i32(glow::TEXTURE_2D_ARRAY, p, v as i32) } self.xup = Some(s.key.clone()) }
        let u = |n: &str| gl.get_uniform_location(self.xp, n); gl.uniform_1_i32(u("t").as_ref(), 0); gl.uniform_4_f32_slice(u("r").as_ref(), &s.r); gl.uniform_1_i32(u("nm").as_ref(), s.nm as i32); let mut k = [0f32; 32]; k[..s.k.len().min(32)].copy_from_slice(&s.k[..s.k.len().min(32)]); gl.uniform_1_f32_slice(u("k").as_ref(), &k);
        gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4); gl.bind_texture(glow::TEXTURE_2D_ARRAY, None); gl.bind_vertex_array(None); gl.enable(glow::BLEND)
    } }
}

fn inverse(m: &[f32; 16]) -> [f32; 16] { // Gauss-Jordan
    let mut a = [[0f64; 8]; 4]; for r in 0..4 { for c in 0..4 { a[r][c] = m[c * 4 + r] as f64 } a[r][4 + r] = 1. }
    for i in 0..4 { let k = (i..4).max_by(|&x, &y| a[x][i].abs().total_cmp(&a[y][i].abs())).unwrap(); a.swap(i, k); let d = a[i][i]; if d.abs() < 1e-12 { return *m } for v in &mut a[i] { *v /= d } let p = a[i]; for (r, q) in a.iter_mut().enumerate() { if r != i { let f = q[i]; for c in 0..8 { q[c] -= f * p[c] } } } }
    let mut o = [0.; 16]; for r in 0..4 { for c in 0..4 { o[c * 4 + r] = a[r][4 + c] as f32 } } o
}
pub fn mul(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] { let mut o = [0.0; 16]; for i in 0..4 { for j in 0..4 { for k in 0..4 { o[j * 4 + i] += a[k * 4 + i] * b[j * 4 + k] } } } o }
