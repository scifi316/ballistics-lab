//! OpenGL drawing of particles (section and 3D) and of the x-ray.
use crate::player::{Picture, Static};
use eframe::glow::{self, HasContext};
use std::sync::Arc;

const RAMP: &str = "vec3 ramp(float t){t=clamp(t,0.,1.);vec3 a=vec3(.10,.13,.28),b=vec3(.13,.45,.62),c=vec3(.35,.75,.52),d=vec3(.96,.82,.30),e=vec3(.93,.34,.20);t*=4.;return t<1.?mix(a,b,t):t<2.?mix(b,c,t-1.):t<3.?mix(c,d,t-2.):mix(d,e,t-3.);}";
pub const RAMP_RGB: [[u8; 3]; 5] = [[26, 33, 71], [33, 115, 158], [89, 191, 133], [245, 209, 77], [237, 87, 51]];
const VS: &str = "layout(location=0) in vec3 p;layout(location=1) in vec4 a;layout(location=2) in vec2 b;layout(location=3) in uint cls;layout(location=4) in uint tag;layout(location=5) in uint size;
uniform vec3 ext;uniform vec2 sym,mir;uniform int mode,cm,top;uniform uint sel;uniform vec4 sec;uniform mat4 mvp;uniform float ps,cut,open;uniform vec3 mc[32];out vec3 col;flat out int lit;flat out float asp;
void main(){vec3 q=p*65535./65534.*ext;float X=(q.x-sym.x)*mir.x,Y=(q.y-sym.y)*mir.y;bool gone=p.x>.99999;float w=float(size)/16.;asp=1./w;lit=mode;
 if(mode==0){if(gone||(tag&sel)==0u){gl_Position=vec4(9.);col=vec3(0);return;}float A=top==1?Y:X;gl_Position=vec4((q.z-sec.x)*sec.z,(A-sec.y)*sec.w,(tag&64u)!=0u?-.1:.1,1.);gl_PointSize=ps*w;}
 else{if(gone||((top==1?X:Y)>cut&&fract(sin(float(gl_VertexID)*12.9898)*43758.5453)<=open)){gl_Position=vec4(9.);col=vec3(0);return;}gl_Position=mvp*vec4(q.z,Y,X,1.);gl_PointSize=ps*w/gl_Position.w;}
 vec3 m=mc[cls];float t=cm==1?a.x*255./200.:cm==2?a.y:cm==3?a.z:cm==4?a.w:cm==5?b.x:b.y;col=cm==0?mix(m,m*.55,b.x*.5):ramp(t);}";
const FS: &str = "in vec3 col;flat in int lit;flat in float asp;out vec4 o;void main(){vec2 c=gl_PointCoord*2.-1.;float s=1.;if(lit==0&&abs(c.x)>asp*1.05)discard;if(lit==1){float r=dot(c,c);if(r>1.)discard;s=.55+.45*dot(normalize(vec3(c.x,-c.y,sqrt(1.-r))),normalize(vec3(-.4,.7,.6)));}o=vec4(col*s,1.);}";
const XV: &str = "out vec2 uv;uniform vec4 r;void main(){vec2 p=vec2(gl_VertexID&1,gl_VertexID>>1);uv=r.xy+p*r.zw;gl_Position=vec4(p*2.-1.,0.,1.);}";
const XF: &str = "in vec2 uv;out vec4 o;uniform sampler2DArray t;uniform int nm;uniform float k[32];void main(){float a=0.;if(uv.x>=0.&&uv.x<=1.&&uv.y>=0.&&uv.y<=1.)for(int i=0;i<nm;i++){float v=texture(t,vec3(uv,float(i))).r;a+=k[i]*v*v*40.;}float I=exp(-a);float n=fract(sin(dot(gl_FragCoord.xy,vec2(12.98,78.23)))*43758.5)-.5;float v=pow(1.-I,.85)+n*.018;o=vec4(vec3(.03,.045,.06)+v*vec3(.86,.95,1.),1.);}";

const SV: &str = "layout(location=0) in vec3 p;layout(location=1) in vec3 n;layout(location=2) in vec4 c;layout(location=3) in float g;uniform mat4 mvp;uniform vec3 off[4];out vec4 col;out vec3 nn;void main(){col=c;nn=n;gl_Position=mvp*vec4(p+off[int(g+.5)],1.);}";
const SF: &str = "in vec4 col;in vec3 nn;uniform vec3 light;uniform float fade;out vec4 o;void main(){if(fract(sin(dot(floor(gl_FragCoord.xy/2.),vec2(12.98,78.23)))*43758.5)<fade)discard;float l=length(nn);float s=l<.5?1.:.42+.58*abs(dot(nn/l,light));o=vec4(col.rgb*s,1.);}";
/// solid bodies; `fade` 0 = solid, 1 = gone
#[derive(Clone)]
pub struct Solids { pub body: Arc<crate::scene::Bodies>, pub mvp: [f32; 16], pub off: [[f32; 3]; 4], pub light: [f32; 3], pub fade: f32, pub clear: bool }

#[derive(Clone)]
pub struct Points { pub frame: Arc<Picture>, pub stat: Arc<Static>, pub key: (String, usize), pub ext: [f32; 3], pub sym: [f32; 2], pub mirrors: Vec<[f32; 2]>, pub d3: bool, pub color: i32, pub top: bool, pub sel: u32, pub sec: [f32; 4], pub mvp: [f32; 16], pub ps: f32, pub cut: f32, /// share of the cut-away part that is hidden
    pub open: f32, pub mats: Vec<[f32; 3]> }
#[derive(Clone)]
pub struct XrayView { pub frame: Arc<Picture>, pub key: (String, usize), pub w: usize, pub h: usize, pub nm: usize, pub r: [f32; 4], pub k: Vec<f32> }

pub struct Painter { pp: glow::Program, xp: glow::Program, vao: glow::VertexArray, xvao: glow::VertexArray, vb: glow::Buffer, sb: glow::Buffer, tex: glow::Texture, up: Option<(String, usize)>, ust: Option<(String, usize)>, xup: Option<(String, usize)>, n: i32, sp: glow::Program, sv: [(glow::VertexArray, glow::Buffer); 2], skey: u64 }
impl Painter {
    pub fn new(gl: &glow::Context) -> Result<Painter, String> { unsafe {
        let prog = |v: &str, f: &str| -> Result<glow::Program, String> { let p = gl.create_program()?; for (t, s) in [(glow::VERTEX_SHADER, v), (glow::FRAGMENT_SHADER, f)] { let o = gl.create_shader(t)?; gl.shader_source(o, &format!("#version 330 core\n{s}")); gl.compile_shader(o); if !gl.get_shader_compile_status(o) { return Err(gl.get_shader_info_log(o)) } gl.attach_shader(p, o) } gl.link_program(p); if gl.get_program_link_status(p) { Ok(p) } else { Err(gl.get_program_info_log(p)) } };
        Ok(Painter { pp: prog(&VS.replacen("void main", &format!("{RAMP}\nvoid main"), 1), FS)?, xp: prog(XV, XF)?, vao: gl.create_vertex_array()?, xvao: gl.create_vertex_array()?, vb: gl.create_buffer()?, sb: gl.create_buffer()?, tex: gl.create_texture()?, up: None, ust: None, xup: None, n: 0, sp: prog(SV, SF)?, sv: [(gl.create_vertex_array()?, gl.create_buffer()?), (gl.create_vertex_array()?, gl.create_buffer()?)], skey: 0 })
    } }
    pub fn points(&mut self, gl: &glow::Context, s: &Points) { unsafe {
        gl.clear_color(0.047, 0.055, 0.067, 1.0); gl.depth_mask(true); gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT); gl.enable(glow::DEPTH_TEST); gl.depth_func(glow::LESS); gl.disable(glow::BLEND); gl.enable(glow::PROGRAM_POINT_SIZE); gl.use_program(Some(self.pp)); gl.bind_vertex_array(Some(self.vao));
        let sk = (s.key.0.clone(), s.frame.stage); if self.ust.as_ref() != Some(&sk) { let t = &s.stat; let n = t.n as i32; gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.sb)); gl.buffer_data_size(glow::ARRAY_BUFFER, 3 * n, glow::STATIC_DRAW); for (i, a) in [&t.mat, &t.tag, &t.size].iter().enumerate() { gl.buffer_sub_data_u8_slice(glow::ARRAY_BUFFER, i as i32 * n, a); gl.vertex_attrib_pointer_i32(3 + i as u32, 1, glow::UNSIGNED_BYTE, 0, i as i32 * n) }
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vb)); gl.vertex_attrib_pointer_f32(0, 3, glow::UNSIGNED_SHORT, true, 12, 0); gl.vertex_attrib_pointer_f32(1, 4, glow::UNSIGNED_BYTE, true, 12, 6); gl.vertex_attrib_pointer_f32(2, 2, glow::UNSIGNED_BYTE, true, 12, 10); for i in 0..6 { gl.enable_vertex_attrib_array(i) } self.n = n; self.ust = Some(sk) }
        if self.up.as_ref() != Some(&s.key) { gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vb)); gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &s.frame.points, glow::STREAM_DRAW); self.up = Some(s.key.clone()) }
        let u = |n: &str| gl.get_uniform_location(self.pp, n); gl.uniform_3_f32_slice(u("ext").as_ref(), &s.ext); gl.uniform_2_f32_slice(u("sym").as_ref(), &s.sym); gl.uniform_1_i32(u("mode").as_ref(), s.d3 as i32); gl.uniform_1_i32(u("cm").as_ref(), s.color); gl.uniform_1_i32(u("top").as_ref(), s.top as i32); gl.uniform_1_u32(u("sel").as_ref(), s.sel);
        gl.uniform_4_f32_slice(u("sec").as_ref(), &s.sec); gl.uniform_matrix_4_f32_slice(u("mvp").as_ref(), false, &s.mvp); gl.uniform_1_f32(u("ps").as_ref(), s.ps); gl.uniform_1_f32(u("cut").as_ref(), s.cut); gl.uniform_1_f32(u("open").as_ref(), s.open); let mut m = [0f32; 96]; for (i, c) in s.mats.iter().take(32).enumerate() { m[3 * i..3 * i + 3].copy_from_slice(c) } gl.uniform_3_f32_slice(u("mc").as_ref(), &m);
        for q in &s.mirrors { gl.uniform_2_f32_slice(u("mir").as_ref(), q); gl.draw_arrays(glow::POINTS, 0, self.n) } gl.bind_vertex_array(None); gl.disable(glow::DEPTH_TEST); gl.enable(glow::BLEND); gl.disable(glow::PROGRAM_POINT_SIZE)
    } }
    pub fn solids(&mut self, gl: &glow::Context, s: &Solids) { unsafe {
        if s.clear { gl.clear_color(0.047, 0.055, 0.067, 1.0); gl.depth_mask(true); gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT) } gl.enable(glow::DEPTH_TEST); gl.depth_func(glow::LEQUAL); gl.disable(glow::BLEND); gl.use_program(Some(self.sp));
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

pub fn mul(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] { let mut o = [0.0; 16]; for i in 0..4 { for j in 0..4 { for k in 0..4 { o[j * 4 + i] += a[k * 4 + i] * b[j * 4 + k] } } } o }
