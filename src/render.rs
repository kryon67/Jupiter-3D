//! OpenGL viewport renderer. Runs inside an egui paint callback.
use crate::{camera::Camera, mesh::*, scene::*};
use egui_glow::glow::{self, HasContext};
use glam::{Mat4, Vec3};
use std::{collections::HashMap, sync::Arc};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shading { Wire, Solid, Material }

/// CPU-side geometry, ready to upload.
#[derive(Default)]
pub struct Geo { pub tri: Vec<f32>, pub batches: Vec<(u16, i32, i32)>, pub lines: Vec<f32> }
const STRIDE: usize = 9; // pos3 normal3 uv2 mask1

pub fn geo(m: &Mesh, angle: f32, mask: Option<&[f32]>, lines: bool) -> Geo {
    let cn = corner_normals(m, angle);
    let mut g = Geo { tri: Vec::with_capacity(m.tri_count() * 3 * STRIDE), ..Default::default() };
    let mut order: Vec<usize> = (0..m.faces.len()).collect();
    order.sort_by_key(|i| m.faces[*i].mat);
    for i in order {
        let f = &m.faces[i];
        let start = (g.tri.len() / STRIDE) as i32;
        for t in m.triangulate_face(f) {
            for c in t {
                let v = f.v[c] as usize;
                let (p, n, u) = (m.pos[v], cn[i][c], f.uv[c]);
                g.tri.extend([p.x, p.y, p.z, n.x, n.y, n.z, u.x, u.y, mask.map_or(0.0, |k| k.get(v).copied().unwrap_or(0.0))]);
            }
        }
        let n = (g.tri.len() / STRIDE) as i32 - start;
        match g.batches.last_mut() {
            Some(b) if b.0 == f.mat => b.2 += n,
            _ => g.batches.push((f.mat, start, n)),
        }
    }
    if !lines { return g; }
    for e in m.edges() {
        for v in e {
            g.lines.extend(m.pos[v as usize].to_array());
        }
    }
    g
}

pub struct DrawObj {
    pub id: u64,
    pub ver: u64,
    pub model: Mat4,
    pub geo: Option<Arc<Geo>>,
    pub mats: Vec<Material>,
    pub selected: bool,
    pub active: bool,
    pub wire: bool,
    /// Bounds in its own space.
    pub bb: (Vec3, Vec3),
}
pub const MAX_LAMPS: usize = 8;
/// `cone` is the cosine of half a spot's angle, or -2 for a bulb that shines everywhere.
pub struct LampDraw { pub pos: Vec3, pub dir: Vec3, pub col: Vec3, pub range: f32, pub cone: f32 }
/// Coloured primitives in world space: pos3 rgba4.
#[derive(Default)]
pub struct Overlay { pub tris: Vec<f32>, pub lines: Vec<f32>, pub points: Vec<f32> }
impl Overlay {
    pub fn v(b: &mut Vec<f32>, p: Vec3, c: [f32; 4]) { b.extend([p.x, p.y, p.z, c[0], c[1], c[2], c[3]]); }
}

pub struct Frame {
    pub cam: Camera,
    pub objs: Vec<DrawObj>,
    pub overlay: Arc<Overlay>,
    pub shading: Shading,
    pub xray: bool,
    pub grid: bool,
    pub checker: bool,
    pub point_size: f32,
    pub outline: bool,
    /// Particles, see `vfx::quads`.
    pub fx: Vec<f32>,
    pub sky: crate::light::Sky,
    pub lamps: Vec<LampDraw>,
}

struct Gpu { ver: u64, vao: glow::VertexArray, vbo: glow::Buffer, lvao: glow::VertexArray, lvbo: glow::Buffer, batches: Vec<(u16, i32, i32)>, lines: i32 }

pub struct Renderer {
    lit: glow::Program,
    flat: glow::Program,
    col: glow::Program,
    edge: glow::Program,
    blit: glow::Program,
    objs: HashMap<u64, Gpu>,
    tex: HashMap<u64, Option<glow::Texture>>,
    dyn_vao: glow::VertexArray,
    dyn_vbo: glow::Buffer,
    fx: glow::Program,
    fx_vao: glow::VertexArray,
    fx_vbo: glow::Buffer,
    empty: glow::VertexArray,
    mask: Option<(glow::Framebuffer, glow::Texture, i32, i32)>,
    ms: Option<Ms>,
    sky: glow::Program,
    plate: glow::Program,
    /// The sun's view: framebuffer, depth picture, and what it was last drawn for.
    sun: Option<(glow::Framebuffer, glow::Texture)>,
    sun_key: u64,
    sun_mat: Mat4,
    sun_r: f32,
}
const SUN_PX: i32 = if crate::MOBILE { 1024 } else { 2048 };
/// Our own antialiased target, so the window itself needs no special pixel format.
struct Ms { fb: glow::Framebuffer, col: glow::Renderbuffer, dep: glow::Renderbuffer, rfb: glow::Framebuffer, tex: glow::Texture, w: i32, h: i32 }

/// Sun with soft shadows, sky light and lamps. All in linear light.
const LIGHT: &str = "vec3 film(vec3 x){ x=max(x,vec3(0.)); return pow(clamp((x*(2.51*x+.03))/(x*(2.43*x+.59)+.14),0.,1.),vec3(1./2.2)); }
uniform vec3 sund, sunc, ambu, ambd; uniform highp sampler2DShadow sm; uniform mat4 smat; uniform bool sh; uniform float soff; uniform int nl; uniform vec4 lp[8], lc[8]; uniform vec3 ld[8];
float shade(vec3 p, vec3 n){ if(!sh) return 1.; vec3 c=(smat*vec4(p+n*soff,1.)).xyz*.5+.5; if(c.x<0.||c.y<0.||c.x>1.||c.y>1.||c.z<0.) return 1.; if(c.z>1.) return 1.; c.z=min(c.z,.9995)-.00025;
  float s=0.; for(int x=-1;x<=1;x++) for(int y=-1;y<=1;y++) s+=texture(sm,vec3(c.xy+vec2(x,y)*1.65/float(textureSize(sm,0).x),c.z)); return s/9.; }
vec3 lamps(vec3 p, vec3 n){ vec3 c=vec3(0.); for(int i=0;i<nl;i++){ vec3 d=lp[i].xyz-p; float q=dot(d,d)/(lp[i].w*lp[i].w); if(q>=1.) continue; d=normalize(d); float k=(1.-q)*(1.-q)*max(dot(n,d),0.); if(lc[i].w>-1.5) k*=smoothstep(lc[i].w,mix(lc[i].w,1.,.25),dot(-d,ld[i])); c+=lc[i].rgb*k; } return c; }
vec3 amb(vec3 n){ return mix(ambd,ambu,n.z*.5+.5); }
";
const FORMA_FILM:&str="vec3 formaFilm(vec3 c){
 c=clamp(c,vec3(0.),vec3(8.))*1.42;
 vec3 l=vec3(.2126,.7152,.0722);
 c*=mix(vec3(.975,1.001,1.035),vec3(1.09,1.02,.90),smoothstep(.1,1.2,dot(c,l)));
 c=clamp(c*(2.51*c+.03)/(c*(2.43*c+.59)+.14),0.,1.);
 c=mix(vec3(dot(c,l)),c,1.065);
 return pow(clamp((c-.5)*1.035+.5,0.,1.),vec3(1./2.2));
}";
const SKY_F: &str = "in vec3 a,b; out vec4 o; uniform float time; uniform bool plain;

#define MOBILE 1
const float tod=15.;
const float PI=3.14159265359;
const float FAR=1800.0;

const vec3 SUN_COLOR=vec3(1.0,0.80,0.44);
const vec3 SKY_LIGHT=vec3(0.52,0.67,0.90);

vec3 sunDirection(){
  /* tod = hour of day (7..18). 15.0 = 3 PM: sun in the west, about 40 degrees up */
  float a=clamp((tod-6.0)/12.0,0.0,1.0)*PI;
  return normalize(vec3(-cos(a)*0.92,max(sin(a),0.05)*0.95,-0.30));
}

float saturate(float v){
  return clamp(v,0.0,1.0);
}

float hash(vec2 p){
  vec3 p3=fract(vec3(p.xyx)*0.1031);
  p3+=dot(p3,p3.yzx+33.33);
  return fract((p3.x+p3.y)*p3.z);
}

float noise(vec2 p){
  vec2 i=floor(p);
  vec2 f=fract(p);

  f=f*f*(3.0-2.0*f);

  return mix(
    mix(hash(i),hash(i+vec2(1,0)),f.x),
    mix(hash(i+vec2(0,1)),hash(i+vec2(1,1)),f.x),
    f.y
  );
}

float fbm(vec2 p){
  float v=0.0;
  float a=0.5;

  mat2 m=mat2(
    1.62,1.18,
    -1.18,1.62
  );

  #if MOBILE
  for(int i=0;i<4;i++){
  #else
  for(int i=0;i<6;i++){
  #endif
    v+=a*noise(p);
    p=m*p+vec2(17.32,9.18);
    a*=0.5;
  }

  return v;
}

vec3 skyBase(vec3 rd){
  vec3 sun=sunDirection();

  float h=max(rd.y,0.0);
  float mu=max(dot(rd,sun),0.0);

  vec3 horizon=vec3(0.52,0.70,0.97);
  vec3 middle=vec3(0.14,0.42,0.92);
  vec3 zenith=vec3(0.04,0.22,0.74);

  vec3 col=mix(
    horizon,middle,
    smoothstep(0.0,0.38,h)
  );

  col=mix(
    col,zenith,
    smoothstep(0.22,0.96,h)
  );

  float rayleigh=0.75*(1.0+mu*mu);

  col+=vec3(0.032,0.056,0.102)
      *rayleigh*exp(-h*3.5);

  float g=0.76;

  float mie=(1.0-g*g)/
    pow(max(1.0+g*g-2.0*g*mu,0.001),1.5);

  col+=SUN_COLOR*mie*0.018;

  col+=SUN_COLOR*pow(mu,3.0)*0.045;
  col+=SUN_COLOR*pow(mu,18.0)*0.20;
  col+=SUN_COLOR*pow(mu,160.0)*1.45;
  col+=SUN_COLOR*pow(mu,1300.0)*4.6;

  float disk=smoothstep(
    0.99984,
    0.99994,
    mu
  );

  col+=vec3(1.0,0.93,0.74)*disk*30.0;

  return col;
}

vec3 sky(vec3 rd){
  vec3 col=skyBase(rd);

  if(rd.y>0.012){ /* a bit of clouds: sparse cumulus */
    vec3 sun=sunDirection();

    vec2 p=rd.xz/(rd.y+0.095)*1.38;

    p+=vec2(time*0.006,time*0.0018);

    float n=fbm(p);

    float shape=smoothstep(
      0.585,0.80,n
    );

    float fade=smoothstep(
      0.012,0.17,rd.y
    );

    float detail=noise(p*8.0);

    float density=saturate(
      shape+detail*0.07-0.025
    );

    float lightSample=fbm(
      p+sun.xz*0.18
    );

    float lighting=clamp(
      0.68+(n-lightSample)*3.2,
      0.12,1.0
    );

    vec3 darkCloud=vec3(0.48,0.60,0.78);
    vec3 brightCloud=vec3(1.62,1.65,1.68);

    vec3 clouds=mix(
      darkCloud,
      brightCloud,
      lighting
    );

    float silver=pow(
      max(dot(rd,sun),0.0),
      14.0
    );

    clouds+=SUN_COLOR*silver*1.1;

    col=mix(
      col,
      clouds,
      density*fade*0.94
    );
  }

  return col;
}


void main(){
 if(plain){o=vec4(vec3(.72),1.);return;}
 vec3 d=normalize(b-a);
 vec3 c=sky(vec3(d.x,d.z,-d.y));
 float facing=max(0.,dot(vec3(d.x,d.z,-d.y),sunDirection()));
 c+=vec3(1.,.77,.48)*pow(facing,42.)*.07;
 o=vec4(formaFilm(c),1.);
}";
/// Half the width of the baseplate, and the size of one square.
pub const PLATE: f32 = 1024.0;
const PLATE_V: &str = "uniform mat4 vp; out vec3 wp; void main(){ vec2 q=vec2((gl_VertexID&1)==0?-1.:1.,(gl_VertexID&2)==0?-1.:1.); wp=vec3(q*SIZE,0.); gl_Position=vp*vec4(wp,1.); }";
const PLATE_F: &str = "in vec3 wp; uniform vec3 eye; uniform bool plain; out vec4 o;

#define MOBILE 1
const float tod=15.;
const float PI=3.14159265359;
const float FAR=1800.0;

const vec3 SUN_COLOR=vec3(1.0,0.80,0.44);
const vec3 SKY_LIGHT=vec3(0.52,0.67,0.90);

vec3 sunDirection(){
  /* tod = hour of day (7..18). 15.0 = 3 PM: sun in the west, about 40 degrees up */
  float a=clamp((tod-6.0)/12.0,0.0,1.0)*PI;
  return normalize(vec3(-cos(a)*0.92,max(sin(a),0.05)*0.95,-0.30));
}

float saturate(float v){
  return clamp(v,0.0,1.0);
}

float hash(vec2 p){
  vec3 p3=fract(vec3(p.xyx)*0.1031);
  p3+=dot(p3,p3.yzx+33.33);
  return fract((p3.x+p3.y)*p3.z);
}

float noise(vec2 p){
  vec2 i=floor(p);
  vec2 f=fract(p);

  f=f*f*(3.0-2.0*f);

  return mix(
    mix(hash(i),hash(i+vec2(1,0)),f.x),
    mix(hash(i+vec2(0,1)),hash(i+vec2(1,1)),f.x),
    f.y
  );
}

float fbm(vec2 p){
  float v=0.0;
  float a=0.5;

  mat2 m=mat2(
    1.62,1.18,
    -1.18,1.62
  );

  #if MOBILE
  for(int i=0;i<4;i++){
  #else
  for(int i=0;i<6;i++){
  #endif
    v+=a*noise(p);
    p=m*p+vec2(17.32,9.18);
    a*=0.5;
  }

  return v;
}

vec3 skyBase(vec3 rd){
  vec3 sun=sunDirection();

  float h=max(rd.y,0.0);
  float mu=max(dot(rd,sun),0.0);

  vec3 horizon=vec3(0.52,0.70,0.97);
  vec3 middle=vec3(0.14,0.42,0.92);
  vec3 zenith=vec3(0.04,0.22,0.74);

  vec3 col=mix(
    horizon,middle,
    smoothstep(0.0,0.38,h)
  );

  col=mix(
    col,zenith,
    smoothstep(0.22,0.96,h)
  );

  float rayleigh=0.75*(1.0+mu*mu);

  col+=vec3(0.032,0.056,0.102)
      *rayleigh*exp(-h*3.5);

  float g=0.76;

  float mie=(1.0-g*g)/
    pow(max(1.0+g*g-2.0*g*mu,0.001),1.5);

  col+=SUN_COLOR*mie*0.018;

  col+=SUN_COLOR*pow(mu,3.0)*0.045;
  col+=SUN_COLOR*pow(mu,18.0)*0.20;
  col+=SUN_COLOR*pow(mu,160.0)*1.45;
  col+=SUN_COLOR*pow(mu,1300.0)*4.6;

  float disk=smoothstep(
    0.99984,
    0.99994,
    mu
  );

  col+=vec3(1.0,0.93,0.74)*disk*30.0;

  return col;
}

float gridLine(vec2 p,float width){
  vec2 derivative=max(
    fwidth(p),
    vec2(0.00001)
  );

  vec2 d=abs(fract(p-0.5)-0.5);

  vec2 line=1.0-smoothstep(
    vec2(width)-derivative*0.55,
    vec2(width)+derivative*0.55,
    d
  );

  float fade=1.0-smoothstep(
    0.28,0.65,
    max(derivative.x,derivative.y)
  );

  return max(line.x,line.y)*fade;
}

vec3 concrete(
  vec3 p,
  vec3 normal,
  vec3 base,
  float distance,
  bool isGround
){
  vec2 st=p.xz;

  if(abs(normal.x)>0.5)st=p.zy;
  if(abs(normal.z)>0.5)st=p.xy;

  float large=noise(st*0.27);
  float medium=noise(st*2.8);
  float fine=noise(st*24.0);

  float nearFade=1.0-smoothstep(
    12.0,85.0,distance
  );

  float variation=
    (large-0.5)*0.085+
    (medium-0.5)*0.04+
    (fine-0.5)*0.035*nearFade;

  vec3 col=base+variation;

  if(isGround){
    vec2 tile=st/4.0;

    float checker=mod(
      floor(tile.x)+floor(tile.y),2.0
    );

    float tileFade=1.0-smoothstep(
      50.0,180.0,distance
    );

    col+=(checker-0.5)*0.05*tileFade;

    float studs=gridLine(st,0.02)*(1.0-smoothstep(6.0,36.0,distance));
    float seam=gridLine(st/4.0,0.02);
    float major=gridLine(st/16.0,0.008);

    col*=1.0-studs*0.14;

    col=mix(
      col,col*0.28,
      seam*0.95
    );

    col=mix(
      col,
      vec3(0.07,0.065,0.055),
      major*0.85
    );

    float weather=noise(st*0.07+4.7);

    col*=0.95+weather*0.1;
  }
  else{
    float seam=gridLine(st/4.0,0.002);

    col*=1.0-seam*0.18;
  }

  return max(col,vec3(0.035));
}

vec3 fresnelSchlick(
  float cosine,vec3 F0
){
  return F0+(1.0-F0)*
    pow(1.0-cosine,5.0);
}

float distributionGGX(
  float NdotH,float roughness
){
  float a=roughness*roughness;
  float a2=a*a;

  float d=NdotH*NdotH*
    (a2-1.0)+1.0;

  return a2/max(PI*d*d,0.0001);
}

float geometrySchlick(
  float NdotV,float roughness
){
  float r=roughness+1.0;
  float k=(r*r)/8.0;

  return NdotV/
    max(NdotV*(1.0-k)+k,0.0001);
}

vec3 lighting(
  vec3 p,
  vec3 normal,
  vec3 view,
  vec3 albedo,
  int hitID
){
  vec3 light=sunDirection();

  vec3 halfVector=normalize(
    view+light+vec3(0.00001)
  );

  float NdotL=max(dot(normal,light),0.0);
  float NdotV=max(dot(normal,view),0.001);
  float NdotH=max(dot(normal,halfVector),0.0);
  float HdotV=max(dot(halfVector,view),0.0);


  float ao=1.;
  float shadow=shade(wp,vec3(0.,0.,1.));
  float roughness=hitID<0?0.72:0.62;

  vec3 F0=vec3(0.035);

  vec3 F=fresnelSchlick(
    HdotV,F0
  );

  float D=distributionGGX(
    NdotH,roughness
  );

  float G=
    geometrySchlick(NdotV,roughness)*
    geometrySchlick(NdotL,roughness);

  vec3 specular=
    D*G*F/max(4.0*NdotV*NdotL,0.001);

  vec3 diffuse=(1.0-F)*albedo/PI;

  vec3 direct=
    (diffuse+specular)*
    SUN_COLOR*6.8*NdotL*shadow;

  float hemisphere=
    normal.y*0.5+0.5;

  vec3 indirect=mix(
    vec3(0.34,0.27,0.17),
    SKY_LIGHT,
    hemisphere
  );

  indirect*=albedo*ao*0.76;

  vec3 bounce=
    vec3(0.20,0.165,0.12)*
    albedo*
    (1.0-max(normal.y,0.0))*
    ao;

  vec3 reflected=reflect(-view,normal);

  vec3 environment=skyBase(
    vec3(
      reflected.x,
      max(reflected.y,0.025),
      reflected.z
    )
  );

  vec3 reflection=
    min(environment,vec3(2.2))*
    fresnelSchlick(NdotV,F0)*
    (1.0-roughness)*ao*0.42;

  return direct+indirect+bounce+reflection;
}


void main(){
 if(plain){
   vec3 n=vec3(0.,0.,1.);
   o=vec4(vec3(.39+.13*shade(wp,n))+.18*lamps(wp,n),1.);
   return;
 }
 vec3 p=vec3(wp.x,wp.z,-wp.y);
 vec3 v=eye-wp;
 vec3 a=concrete(p,vec3(0.,1.,0.),vec3(.285,.31,.355),length(v),true);
 vec3 c=lighting(p,vec3(0.,1.,0.),normalize(vec3(v.x,v.z,-v.y)),a,-1);
 o=vec4(formaFilm(c+a*lamps(wp,vec3(0.,0.,1.))),1.);
}";
const LIT_V: &str = "layout(location=0) in vec3 p; layout(location=1) in vec3 n; layout(location=2) in vec2 uv; layout(location=3) in float mk;
uniform mat4 vp, model; uniform mat3 nm; out vec3 wp, wn; out vec2 vuv; out float vmk;
void main(){ vec4 w = model*vec4(p,1.); wp=w.xyz; wn=nm*n; vuv=uv; vmk=mk; gl_Position=vp*w; }";
const LIT_F: &str = "in vec3 wp, wn; in vec2 vuv; in float vmk; out vec4 o;
uniform vec3 eye, right, up, fwd; uniform vec4 color; uniform vec3 mre; uniform int mode; uniform bool has_tex, checker, ortho; uniform sampler2D tex; uniform float alpha;
uniform vec3 top, low;
uniform bool floor_on, plain;
// What a surface mirrors: the sky with soft clouds and the glare around the sun above, matte concrete below.
vec3 env(vec3 p, vec3 d, float r, float s){
  if(plain) return mix(vec3(.23),vec3(.55),smoothstep(-.08-r*.6,.08+r*.6,d.z));
  float up=max(d.z,0.), g=(1.-r)*(1.-r); vec3 c=mix(low,top,pow(up,.55));
  vec2 q=d.xy/(up+.22); float n=sin(q.x*1.7+sin(q.y*1.3)*1.2)*sin(q.y*2.1+sin(q.x*.9+1.)*1.4);
  c=mix(c,ambu*1.1+sunc*.75,smoothstep(.05,.75,n)*smoothstep(.03,.3,up)*.6*g);
  vec3 f=ambd;
  if(floor_on){ float t=max(p.z,0.)/max(-d.z,1e-3);
    f=vec3(.285,.31,.355)*(ambu+sunc*max(sund.z,0.)*.8)*(1.-.55*exp(-t*1.4)); f=mix(low,f,exp(-t*.02)); }
  c=mix(f,c,smoothstep(-.02-r*.6,.02+r*.6,d.z)); c=mix(c,amb(d),r*r);
  float a=max(dot(d,sund),0.); return c+sunc*(s*pow(a,mix(900.,4.,sqrt(r)))*mix(9.,.35,sqrt(r))+pow(a,10.)*.5*g*smoothstep(-.1,.1,d.z)); }
void main(){
  vec3 V = ortho ? -fwd : normalize(eye-wp); vec3 N=normalize(wn); bool back=!gl_FrontFacing; if(back) N=-N;
  vec4 base=color; if(has_tex) base*=texture(tex,vuv);
  if(base.a<.05) discard;
  if(checker){ vec2 c=floor(vuv*8.); float k=mod(c.x+c.y,2.); vec2 q=fract(vuv); base.rgb=mix(vec3(.16),vec3(.78),k)*mix(vec3(1.),vec3(q.x*.7+.3,q.y*.7+.3,.75),.45); }
  vec3 c;
  if(mode==0){
    vec3 a=pow(base.rgb,vec3(2.2)); float k=max(dot(N,sund),0.), s=k>0.?shade(wp,N):0.;
    // A little light from the viewer keeps faces turned from the sun readable.
    c=a*(amb(N)+sunc*k*s+lamps(wp,N)+ambu*.22*max(dot(N,V),0.)+mre.z)+sunc*s*.05*pow(max(dot(reflect(-V,N),sund),0.),24.);
    c=film(c);
  } else {
    vec3 a=pow(base.rgb,vec3(2.2)); float m=mre.x, r=clamp(mre.y,.04,1.); float nv=max(dot(N,V),1e-3);
    vec3 f0=mix(vec3(mix(.05,.04,smoothstep(.1,.5,r))),a,m); vec3 F=f0+(max(vec3((1.-r)*(.6+.4*m)),f0)-f0)*pow(1.-nv,5.);
    vec3 R=reflect(-V,N); float k=max(dot(N,sund),0.), q=k>0.?shade(wp,N):0.; vec3 s=env(wp,R,r,q);
    c=a*(1.-m)*(1.-F)*(amb(N)+sunc*k*q+lamps(wp,N)+ambu*.12*nv)+s*F*mix(1.,.75,r)+F*lamps(wp,R)*.5+a*mre.z*2.;
    // GGX direct highlights. The sky reflection above supplies the broad lobe.
    vec3 H=normalize(V+sund+vec3(.00001));
    float nh=max(dot(N,H),0.), hv=clamp(dot(H,V),0.,1.);
    float a2=max(r*r*r*r,.0002), den=nh*nh*(a2-1.)+1.;
    float D=a2/(3.141593*den*den);
    float gk=(r+1.)*(r+1.)*.125;
    float G=nv/(nv*(1.-gk)+gk)*k/(k*(1.-gk)+gk);
    vec3 fres=f0+(1.-f0)*pow(1.-hv,5.);
    c+=min(vec3(12.),sunc*q*fres*(D*G/(4.*nv)));
    // See-through things turn into mirrors where they are looked at from the side.
    if(base.a<.999) base.a=mix(base.a,1.,clamp(max(F.r,max(F.g,F.b)),0.,1.));
    c=film(c);
  }
  c=mix(c,vec3(.10,.10,.11),vmk*.75);
  if(back) c*=.8;
  o=vec4(c, base.a*alpha); o.rgb*=o.a;
}";
const FLAT_V: &str = "layout(location=0) in vec3 p; uniform mat4 mvp; uniform float bias; void main(){ gl_Position=mvp*vec4(p,1.); gl_Position.z-=bias*gl_Position.w; }";
const FLAT_F: &str = "uniform vec4 color; out vec4 o; void main(){ o=vec4(color.rgb*color.a,color.a); }";
const COL_V: &str = "layout(location=0) in vec3 p; layout(location=1) in vec4 c; uniform mat4 vp; uniform float bias, ps; out vec4 vc; void main(){ gl_Position=vp*vec4(p,1.); gl_Position.z-=bias*gl_Position.w; gl_PointSize=ps; vc=c; }";
const COL_F: &str = "in vec4 vc; uniform bool pt; out vec4 o; void main(){ float a=vc.a; if(pt){ float d=length(gl_PointCoord-.5)*2.; a*=1.-smoothstep(.75,1.,d); if(a<.02) discard; } o=vec4(vc.rgb*a,a); }";
const SKY_V: &str = "uniform mat4 ivp; out vec3 a,b; vec3 u(vec2 q,float z){ vec4 r=ivp*vec4(q,z,1.); return r.xyz/r.w; }
void main(){ vec2 q=vec2(gl_VertexID==1?3.:-1., gl_VertexID==2?3.:-1.); a=u(q,-1.); b=u(q,1.); gl_Position=vec4(q,0.,1.); }";

const FX_V: &str = "layout(location=0) in vec3 p; layout(location=1) in vec2 q; layout(location=2) in vec4 c; layout(location=3) in vec3 k; uniform mat4 vp; out vec2 uv; out vec4 vc; flat out vec3 vk; void main(){ gl_Position=vp*vec4(p,1.); uv=q; vc=c; vk=k; }";
/// Every particle look is drawn from maths, so there are no pictures to load.
const FX_F: &str = "in vec2 uv; in vec4 vc; flat in vec3 vk; out vec4 o;
float h(vec2 p){ p=fract(p*vec2(.1031,.1030)); p+=dot(p,p.yx+33.33); return fract((p.x+p.y)*p.x); }
float n2(vec2 p){ vec2 i=floor(p), f=fract(p); f=f*f*(3.-2.*f); return mix(mix(h(i),h(i+vec2(1,0)),f.x),mix(h(i+vec2(0,1)),h(i+vec2(1,1)),f.x),f.y); }
float fbm(vec2 p){ return n2(p)*.55+n2(p*2.1+7.)*.3+n2(p*4.3+19.)*.15; }
void main(){
  float r=length(uv), a=0., core=0.; int k=int(vk.x+.5); vec2 s=vec2(vk.z*83.,vk.z*47.);
  if(k==0){ a=pow(max(1.-r,0.),1.6); core=smoothstep(.45,0.,r); }
  else if(k==1){ a=pow(max(1.-r,0.),1.1); a=min(a*1.8,1.); core=smoothstep(.7,.1,r); }
  else if(k==2){ float f=fbm(uv*1.9+s); a=smoothstep(1.,.15,r+(f-.5)*.95)*(.55+.6*f); a*=smoothstep(1.,.8,r); }
  else if(k==3){ vec2 q=uv; q.x+=(fbm(vec2(uv.y*1.6,s.x))-.5)*.5; float w=mix(.72,.1,smoothstep(-.7,.95,q.y)); float d=length(vec2(q.x/w,min(q.y+.25,0.)*1.5)); a=smoothstep(1.,.1,d)*smoothstep(1.,.35,uv.y)*smoothstep(1.,.75,r); a*=.6+.6*fbm(uv*2.2+s); core=smoothstep(.6,0.,d)*smoothstep(.3,-.6,uv.y); }
  else if(k==4){ vec2 q=abs(uv); float g=max(1.-q.x*9.*(q.y+.12)-q.y,0.)+max(1.-q.y*9.*(q.x+.12)-q.x,0.); a=clamp(g*.8,0.,1.)*smoothstep(1.,.6,r); core=smoothstep(.25,0.,r); }
  else if(k==5){ a=smoothstep(.16,0.,abs(r-.8)); }
  else { vec2 q=abs(uv); a=1.-smoothstep(.92,1.,max(q.x,q.y)); }
  a=clamp(a,0.,1.)*vc.a; if(a<.003) discard;
  vec3 c=mix(vc.rgb,vec3(1.),core*.55*vk.y);
  o=vec4(c*a,a*(1.-vk.y));
}";
const EDGE_V: &str = "out vec2 uv; void main(){ vec2 q=vec2(gl_VertexID==1?3.:-1., gl_VertexID==2?3.:-1.); uv=q*.5+.5; gl_Position=vec4(q,0.,1.); }";
const EDGE_F: &str = "in vec2 uv; uniform sampler2D tex; uniform vec2 px; out vec4 o;
void main(){ vec2 c=texture(tex,uv).rg; if(c.r>.5) discard; vec2 m=vec2(0.); for(int i=0;i<16;i++){ float t=float(i)*.3927; for(int k=1;k<=2;k++) m=max(m,texture(tex,uv+vec2(cos(t),sin(t))*px*float(k)).rg/(k==1?1.:1.35)); }
  if(m.r<.05) discard; vec3 col=m.g>.4?vec3(1.,.62,.26):vec3(.93,.40,.12); o=vec4(col*m.r,m.r); }";

unsafe fn prog(gl: &glow::Context, v: &str, f: &str) -> Result<glow::Program, String> {
    let head = if gl.version().is_embedded { "#version 300 es\nprecision highp float;precision highp int;precision highp sampler2DShadow;\n" } else { "#version 330 core\n" };
    let p = gl.create_program()?;
    for (k, s) in [(glow::VERTEX_SHADER, v), (glow::FRAGMENT_SHADER, f)] {
        let sh = gl.create_shader(k)?;
        gl.shader_source(sh, &format!("{head}{s}"));
        gl.compile_shader(sh);
        if !gl.get_shader_compile_status(sh) {
            return Err(gl.get_shader_info_log(sh));
        }
        gl.attach_shader(p, sh);
    }
    gl.link_program(p);
    if gl.get_program_link_status(p) { Ok(p) } else { Err(gl.get_program_info_log(p)) }
}
fn bytes(v: &[f32]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, v.len() * 4) }
}

impl Renderer {
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        unsafe {
            let (dyn_vao, dyn_vbo) = (gl.create_vertex_array()?, gl.create_buffer()?);
            gl.bind_vertex_array(Some(dyn_vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(dyn_vbo));
            attr(gl, &[3, 4]);
            let (fx_vao, fx_vbo) = (gl.create_vertex_array()?, gl.create_buffer()?);
            gl.bind_vertex_array(Some(fx_vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(fx_vbo));
            attr(gl, &[3, 2, 4, 3]);
            gl.bind_vertex_array(None);
            Ok(Renderer {
                sky: prog(gl, SKY_V, &format!("{FORMA_FILM}{SKY_F}"))?, plate: prog(gl, &PLATE_V.replace("SIZE", &format!("{PLATE:.1}")), &format!("{LIGHT}{FORMA_FILM}{PLATE_F}"))?, sun: None, sun_key: 0, sun_mat: Mat4::IDENTITY, sun_r: 1.0,
                lit: prog(gl, LIT_V, &format!("{LIGHT}{LIT_F}"))?, flat: prog(gl, FLAT_V, FLAT_F)?, col: prog(gl, COL_V, COL_F)?, edge: prog(gl, EDGE_V, EDGE_F)?,
                objs: HashMap::new(), tex: HashMap::new(), dyn_vao, dyn_vbo, fx: prog(gl, FX_V, FX_F)?, fx_vao, fx_vbo, empty: gl.create_vertex_array()?, mask: None, ms: None, blit: prog(gl, EDGE_V, "in vec2 uv; uniform sampler2D tex; out vec4 o; void main(){ o=texture(tex,uv); }")?,
            })
        }
    }

    fn upload(&mut self, gl: &glow::Context, f: &Frame) {
        unsafe {
            if !self.tex.is_empty() {
                let used: std::collections::HashSet<_> = f.objs.iter()
                    .flat_map(|o| o.mats.iter()).filter_map(|m| m.tex.as_ref().map(|t| t.id)).collect();
                self.tex.retain(|id, handle| {
                    if used.contains(id) { return true; }
                    if let Some(texture) = handle.take() { gl.delete_texture(texture); }
                    false
                });
            }
            for o in &f.objs {
                for t in o.mats.iter().filter_map(|m| m.tex.as_ref()) {
                    self.tex.entry(t.id).or_insert_with(|| {
                        let im = image::load_from_memory(&t.bytes).ok()?;
                        let limit = if crate::MOBILE { 1024 } else { 2048 };
                        let mut im = if im.width().max(im.height()) > limit { im.thumbnail(limit, limit) } else { im }.into_rgba8();
                        let id = gl.create_texture().ok()?;
                        gl.bind_texture(glow::TEXTURE_2D, Some(id));
                        // Row 0 is V=0 at the bottom.
                        image::imageops::flip_vertical_in_place(&mut im);
                        gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, im.width() as i32, im.height() as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&im)));
                        gl.generate_mipmap(glow::TEXTURE_2D);
                        // The strips of a coat's colors must not run together from afar.
                        if t.name == "Coat" { gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAX_LEVEL, 3); }
                        for (k, v) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::REPEAT), (glow::TEXTURE_WRAP_T, glow::REPEAT)] { gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32); }
                        Some(id)
                    });
                }
                let Some(g) = &o.geo else { continue };
                if self.objs.get(&o.id).is_some_and(|x| x.ver == o.ver) { continue; }
                if !self.objs.contains_key(&o.id) {
                    let mk = |a: &[i32]| -> Option<(glow::VertexArray, glow::Buffer)> { let (v, b) = (gl.create_vertex_array().ok()?, gl.create_buffer().ok()?); gl.bind_vertex_array(Some(v)); gl.bind_buffer(glow::ARRAY_BUFFER, Some(b)); attr(gl, a); Some((v, b)) };
                    let (Some((vao, vbo)), Some((lvao, lvbo))) = (mk(&[3, 3, 2, 1]), mk(&[3])) else { continue };
                    self.objs.insert(o.id, Gpu { ver: 0, vao, vbo, lvao, lvbo, batches: vec![], lines: 0 });
                }
                let x = self.objs.get_mut(&o.id).unwrap();
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(x.vbo));
                gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(&g.tri), glow::DYNAMIC_DRAW);
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(x.lvbo));
                gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(&g.lines), glow::DYNAMIC_DRAW);
                x.batches = g.batches.clone();
                x.lines = g.lines.len() as i32 / 3;
                x.ver = o.ver;
            }
            let live: std::collections::HashSet<u64> = f.objs.iter().map(|o| o.id).collect();
            self.objs.retain(|k, x| {
                let keep = live.contains(k);
                if !keep { gl.delete_vertex_array(x.vao); gl.delete_vertex_array(x.lvao); gl.delete_buffer(x.vbo); gl.delete_buffer(x.lvbo); }
                keep
            });
        }
    }

    unsafe fn target(&mut self, gl: &glow::Context, w: i32, h: i32) {
        if self.ms.as_ref().is_some_and(|m| (m.w, m.h) == (w, h)) { return; }
        if let Some(m) = self.ms.take() { gl.delete_framebuffer(m.fb); gl.delete_framebuffer(m.rfb); gl.delete_renderbuffer(m.col); gl.delete_renderbuffer(m.dep); gl.delete_texture(m.tex); }
        let n = gl.get_parameter_i32(glow::MAX_SAMPLES).min(4);
        self.ms = (|| -> Result<Ms, String> {
            let m = Ms { fb: gl.create_framebuffer()?, col: gl.create_renderbuffer()?, dep: gl.create_renderbuffer()?, rfb: gl.create_framebuffer()?, tex: gl.create_texture()?, w, h };
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(m.fb));
            for (r, f, a) in [(m.col, glow::RGBA8, glow::COLOR_ATTACHMENT0), (m.dep, glow::DEPTH_COMPONENT24, glow::DEPTH_ATTACHMENT)] {
                gl.bind_renderbuffer(glow::RENDERBUFFER, Some(r));
                gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, n, f, w, h);
                gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, a, glow::RENDERBUFFER, Some(r));
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(m.rfb));
            gl.bind_texture(glow::TEXTURE_2D, Some(m.tex));
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
            for (k, v) in [(glow::TEXTURE_MIN_FILTER, glow::NEAREST), (glow::TEXTURE_MAG_FILTER, glow::NEAREST)] { gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32); }
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(m.tex), 0);
            Ok(m)
        })().ok();
    }

    /// Draw the scene as the sun sees it, if anything moved since last time.
    unsafe fn shadows(&mut self, gl: &glow::Context, f: &Frame, dir: Vec3) -> bool {
        use std::hash::{Hash, Hasher};
        let mut b: Option<(Vec3, Vec3)> = None;
        let mut h = std::collections::hash_map::DefaultHasher::new();
        dir.to_array().map(f32::to_bits).hash(&mut h);
        for o in &f.objs {
            if o.ver == u64::MAX { continue; } // View-only camera bodies never cast shadows.
            (o.id, o.ver, o.model.to_cols_array().map(f32::to_bits)).hash(&mut h);
            o.mats.iter().for_each(|m| (m.color[3] < 0.5).hash(&mut h));
            for i in 0..8 { let p = o.model.transform_point3(Vec3::new(if i & 1 == 0 { o.bb.0.x } else { o.bb.1.x }, if i & 2 == 0 { o.bb.0.y } else { o.bb.1.y }, if i & 4 == 0 { o.bb.0.z } else { o.bb.1.z })); if p.is_finite() { b = Some(b.map_or((p, p), |(a, c)| (a.min(p), c.max(p)))); } }
        }
        let Some((lo, hi)) = b else { return false };
        if self.sun.is_none() {
            self.sun = (|| -> Result<_, String> {
                let (fb, t) = (gl.create_framebuffer()?, gl.create_texture()?);
                gl.bind_texture(glow::TEXTURE_2D, Some(t));
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::DEPTH_COMPONENT24 as i32, SUN_PX, SUN_PX, 0, glow::DEPTH_COMPONENT, glow::UNSIGNED_INT, glow::PixelUnpackData::Slice(None));
                for (k, v) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE), (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE), (glow::TEXTURE_COMPARE_MODE, glow::COMPARE_REF_TO_TEXTURE), (glow::TEXTURE_COMPARE_FUNC, glow::LEQUAL)] { gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32); }
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fb));
                gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::TEXTURE_2D, Some(t), 0);
                gl.draw_buffers(&[glow::NONE]);
                gl.read_buffer(glow::NONE);
                if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE { return Err("no shadows here".into()); }
                Ok((fb, t))
            })().ok();
            self.sun_key = 0;
        }
        let Some((fb, _)) = self.sun else { return false };
        let key = h.finish() | 1;
        if key == self.sun_key { return true; }
        self.sun_key = key;
        let (c, r) = ((lo + hi) * 0.5, ((hi - lo).length() * 0.5).max(0.1) * 1.02);
        self.sun_r = r;
        self.sun_mat = Mat4::orthographic_rh_gl(-r, r, -r, r, 0.0, r * 4.0) * Mat4::look_to_rh(c + dir * r * 2.0, -dir, if dir.z.abs() > 0.99 { Vec3::Y } else { Vec3::Z });
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fb));
        gl.disable(glow::SCISSOR_TEST);
        gl.viewport(0, 0, SUN_PX, SUN_PX);
        gl.depth_mask(true);
        gl.enable(glow::DEPTH_TEST);
        gl.depth_func(glow::LEQUAL);
        gl.disable(glow::CULL_FACE);
        gl.clear_depth_f32(1.0);
        gl.clear(glow::DEPTH_BUFFER_BIT);
        gl.enable(glow::POLYGON_OFFSET_FILL);
        gl.polygon_offset(2.0, 4.0);
        gl.use_program(Some(self.flat));
        gl.uniform_1_f32(gl.get_uniform_location(self.flat, "bias").as_ref(), 0.0);
        for o in &f.objs {
            if o.ver == u64::MAX { continue; }
            let Some(g) = self.objs.get(&o.id) else { continue };
            gl.uniform_matrix_4_f32_slice(gl.get_uniform_location(self.flat, "mvp").as_ref(), false, &(self.sun_mat * o.model).to_cols_array());
            gl.bind_vertex_array(Some(g.vao));
            for b in &g.batches { if o.mats.get(b.0 as usize).or(o.mats.last()).is_none_or(|m| m.color[3] >= 0.5) { gl.draw_arrays(glow::TRIANGLES, b.1, b.2); } }
        }
        gl.disable(glow::POLYGON_OFFSET_FILL);
        true
    }
    /// Hand a program everything about the light.
    unsafe fn lights(&self, gl: &glow::Context, p: glow::Program, f: &Frame, d: &crate::light::Day, sh: bool) {
        let u = |n: &str| gl.get_uniform_location(p, n);
        for (n, v) in [("sund", d.dir), ("sunc", d.sun), ("ambu", d.up), ("ambd", d.down), ("top", d.top), ("low", d.low)] { gl.uniform_3_f32(u(n).as_ref(), v.x, v.y, v.z); }
        gl.uniform_1_i32(u("plain").as_ref(), f.sky.plain as i32);
        gl.uniform_1_i32(u("sh").as_ref(), sh as i32);
        // Shadow samplers and picture samplers may not share a unit, even unused.
        gl.uniform_1_i32(u("sm").as_ref(), 1);
        gl.active_texture(glow::TEXTURE1);
        gl.bind_texture(glow::TEXTURE_2D, self.sun.map(|s| s.1));
        gl.active_texture(glow::TEXTURE0);
        gl.uniform_1_f32(u("soff").as_ref(), self.sun_r * 3.0 / SUN_PX as f32);
        gl.uniform_matrix_4_f32_slice(u("smat").as_ref(), false, &self.sun_mat.to_cols_array());
        gl.uniform_1_i32(u("nl").as_ref(), f.lamps.len() as i32);
        for (i, l) in f.lamps.iter().enumerate() {
            gl.uniform_4_f32(u(&format!("lp[{i}]")).as_ref(), l.pos.x, l.pos.y, l.pos.z, l.range);
            gl.uniform_4_f32(u(&format!("lc[{i}]")).as_ref(), l.col.x, l.col.y, l.col.z, l.cone);
            gl.uniform_3_f32(u(&format!("ld[{i}]")).as_ref(), l.dir.x, l.dir.y, l.dir.z);
        }
    }

    /// `vp`: viewport in pixels from the bottom-left. `target`: framebuffer to return to.
    pub fn paint(&mut self, gl: &glow::Context, f: &Frame, vp: [i32; 4], target: Option<glow::Framebuffer>) {
        let [x, y, w, h] = vp;
        if w < 2 || h < 2 { return; }
        // Keep the dummy's GPU buffers between the two menu cards.
        if !f.objs.is_empty() || f.grid { self.upload(gl, f); }
        let m = f.cam.view_proj(w as f32 / h as f32);
        let mf = m.to_cols_array();
        unsafe {
            let u = |p, n: &str| gl.get_uniform_location(p, n);
            // Selection mask
            let sel = f.outline && f.objs.iter().any(|o| o.selected);
            if sel {
                if self.mask.map_or(true, |k| (k.2, k.3) != (w, h)) {
                    if let Some(k) = self.mask.take() { gl.delete_framebuffer(k.0); gl.delete_texture(k.1); }
                    if let (Ok(fb), Ok(t)) = (gl.create_framebuffer(), gl.create_texture()) {
                        gl.bind_texture(glow::TEXTURE_2D, Some(t));
                        gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w, h, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
                        for (k, v) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE), (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE)] { gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32); }
                        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fb));
                        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(t), 0);
                        self.mask = Some((fb, t, w, h));
                    }
                }
                if let Some(k) = self.mask {
                    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(k.0));
                    gl.disable(glow::SCISSOR_TEST);
                    gl.disable(glow::BLEND);
                    gl.disable(glow::DEPTH_TEST);
                    gl.disable(glow::CULL_FACE);
                    gl.viewport(0, 0, w, h);
                    gl.clear_color(0., 0., 0., 0.);
                    gl.clear(glow::COLOR_BUFFER_BIT);
                    gl.use_program(Some(self.flat));
                    gl.uniform_1_f32(u(self.flat, "bias").as_ref(), 0.0);
                    for pass in [false, true] {
                        for o in f.objs.iter().filter(|o| o.selected && o.active == pass) {
                            let Some(g) = self.objs.get(&o.id) else { continue };
                            gl.uniform_matrix_4_f32_slice(u(self.flat, "mvp").as_ref(), false, &(m * o.model).to_cols_array());
                            gl.uniform_4_f32(u(self.flat, "color").as_ref(), 1.0, if pass { 1.0 } else { 0.0 }, 0.0, 1.0);
                            gl.bind_vertex_array(Some(g.vao));
                            gl.draw_arrays(glow::TRIANGLES, 0, g.batches.iter().map(|b| b.2).sum());
                            gl.bind_vertex_array(Some(g.lvao));
                            gl.draw_arrays(glow::LINES, 0, g.lines);
                        }
                    }
                }
            }
            let day = crate::light::Sky {plain:f.sky.plain,..Default::default()}.day();
            let lit = f.shading != Shading::Wire;
            let sh = lit && crate::light::Sky::default().shadows && !f.xray && self.shadows(gl, f, day.dir);
            self.target(gl, w, h);
            gl.bind_framebuffer(glow::FRAMEBUFFER, self.ms.as_ref().map(|m| m.fb));
            gl.disable(glow::SCISSOR_TEST);
            gl.viewport(0, 0, w, h);
            gl.clear_color(0., 0., 0., 0.);
            gl.clear(glow::COLOR_BUFFER_BIT);
            gl.depth_mask(true);
            gl.clear_depth_f32(1.0);
            gl.clear(glow::DEPTH_BUFFER_BIT);
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            gl.disable(glow::CULL_FACE);
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            if !gl.version().is_embedded { gl.enable(glow::PROGRAM_POINT_SIZE); }
            if lit {
                gl.depth_mask(false);
                gl.disable(glow::DEPTH_TEST);
                gl.use_program(Some(self.sky));
                gl.uniform_1_i32(u(self.sky,"plain").as_ref(),f.sky.plain as i32);
                static CLOCK: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
                gl.uniform_1_f32(u(self.sky,"time").as_ref(), CLOCK.get_or_init(std::time::Instant::now).elapsed().as_secs_f32());
                gl.uniform_matrix_4_f32_slice(u(self.sky, "ivp").as_ref(), false, &m.inverse().to_cols_array());
                for (n, v) in [("top", day.top), ("low", day.low), ("sund", day.dir), ("sunc", day.sun)] { gl.uniform_3_f32(u(self.sky, n).as_ref(), v.x, v.y, v.z); }
                gl.bind_vertex_array(Some(self.empty));
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
                gl.enable(glow::DEPTH_TEST);
                gl.depth_mask(true);
                // From underneath, the plate would only be in the way.
                if crate::light::Sky::default().base && if f.cam.ortho { f.cam.forward().z < 0.0 } else { f.cam.eye().z > 0.0 } {
                    let p = self.plate;
                    gl.use_program(Some(p));
                    self.lights(gl, p, f, &day, sh);
                    gl.uniform_matrix_4_f32_slice(u(p, "vp").as_ref(), false, &mf);
                    let e = f.cam.eye();
                    gl.uniform_3_f32(u(p, "eye").as_ref(), e.x, e.y, e.z);
                    gl.uniform_1_f32(u(p, "fog").as_ref(), (f.cam.dist * 4.0).max(260.0));
                    // Things standing on it win where they touch.
                    gl.enable(glow::POLYGON_OFFSET_FILL);
                    gl.polygon_offset(1.0, 2.0);
                    gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
                    gl.disable(glow::POLYGON_OFFSET_FILL);
                }
                let p = self.lit;
                gl.use_program(Some(p));
                gl.uniform_matrix_4_f32_slice(u(p, "vp").as_ref(), false, &mf);
                let (e, r, up, fw) = (f.cam.eye(), f.cam.right(), f.cam.up(), f.cam.forward());
                for (n, v) in [("eye", e), ("right", r), ("up", up), ("fwd", fw)] { gl.uniform_3_f32(u(p, n).as_ref(), v.x, v.y, v.z); }
                gl.uniform_1_i32(u(p, "mode").as_ref(), (f.shading == Shading::Material) as i32);
                gl.uniform_1_i32(u(p, "checker").as_ref(), f.checker as i32);
                gl.uniform_1_i32(u(p, "floor_on").as_ref(), crate::light::Sky::default().base as i32);
                gl.uniform_1_i32(u(p, "ortho").as_ref(), f.cam.ortho as i32);
                gl.uniform_1_i32(u(p, "tex").as_ref(), 0);
                self.lights(gl, p, f, &day, sh);
                gl.uniform_1_f32(u(p, "alpha").as_ref(), if f.xray { 0.45 } else { 1.0 });
                let (ul, un, uc, um, ut) = (u(p, "model"), u(p, "nm"), u(p, "color"), u(p, "mre"), u(p, "has_tex"));
                gl.active_texture(glow::TEXTURE0);
                // Solid things first, then see-through ones.
                let def = Material::default();
                for pass in [false, true] {
                    gl.depth_mask(!pass && !f.xray);
                    for o in &f.objs {
                        let Some(g) = self.objs.get(&o.id) else { continue };
                        let mut bound = false;
                        for b in &g.batches {
                            let mt = o.mats.get(b.0 as usize).or(o.mats.last()).unwrap_or(&def);
                            if (mt.color[3] < 0.999) != pass { continue; }
                            if !bound {
                                gl.uniform_matrix_4_f32_slice(ul.as_ref(), false, &o.model.to_cols_array());
                                let nm = glam::Mat3::from_mat4(o.model).inverse().transpose();
                                gl.uniform_matrix_3_f32_slice(un.as_ref(), false, &nm.to_cols_array());
                                gl.bind_vertex_array(Some(g.vao));
                                gl.front_face(if o.model.determinant() < 0.0 { glow::CW } else { glow::CCW });
                                bound = true;
                            }
                            let t = mt.tex.as_ref().and_then(|t| self.tex.get(&t.id).copied().flatten());
                            gl.bind_texture(glow::TEXTURE_2D, t);
                            gl.uniform_1_i32(ut.as_ref(), t.is_some() as i32);
                            gl.uniform_4_f32(uc.as_ref(), mt.color[0], mt.color[1], mt.color[2], mt.color[3]);
                            gl.uniform_3_f32(um.as_ref(), mt.metallic, mt.roughness, mt.emission);
                            gl.draw_arrays(glow::TRIANGLES, b.1, b.2);
                        }
                    }
                }
                gl.front_face(glow::CCW);
                gl.depth_mask(true);
            }
            gl.use_program(Some(self.flat));
            for o in &f.objs {
                let Some(g) = self.objs.get(&o.id) else { continue };
                let loose = g.batches.is_empty();
                if !(o.wire || loose || f.shading == Shading::Wire) { continue; }
                gl.uniform_matrix_4_f32_slice(u(self.flat, "mvp").as_ref(), false, &(m * o.model).to_cols_array());
                gl.uniform_1_f32(u(self.flat, "bias").as_ref(), 1.5e-5);
                let c = if o.selected && f.outline { [1.0, 0.55, 0.2, 0.9] } else if f.shading == Shading::Wire || loose { [0.75, 0.75, 0.78, 0.55] } else { [0.0, 0.0, 0.0, 0.45] };
                gl.uniform_4_f32(u(self.flat, "color").as_ref(), c[0], c[1], c[2], c[3]);
                gl.bind_vertex_array(Some(g.lvao));
                gl.draw_arrays(glow::LINES, 0, g.lines);
            }
            if !f.fx.is_empty() {
                gl.use_program(Some(self.fx));
                gl.uniform_matrix_4_f32_slice(u(self.fx, "vp").as_ref(), false, &mf);
                gl.depth_mask(false);
                gl.bind_vertex_array(Some(self.fx_vao));
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.fx_vbo));
                gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(&f.fx), glow::STREAM_DRAW);
                gl.draw_arrays(glow::TRIANGLES, 0, (f.fx.len() / crate::vfx::STRIDE) as i32);
                gl.depth_mask(true);
            }
            // Edit overlay
            if f.xray || f.shading == Shading::Wire { gl.disable(glow::DEPTH_TEST); }
            gl.depth_mask(false);
            gl.use_program(Some(self.col));
            gl.uniform_matrix_4_f32_slice(u(self.col, "vp").as_ref(), false, &mf);
            gl.uniform_1_f32(u(self.col, "ps").as_ref(), f.point_size);
            gl.bind_vertex_array(Some(self.dyn_vao));
            for (b, k, bias) in [(&f.overlay.tris, glow::TRIANGLES, 1e-5), (&f.overlay.lines, glow::LINES, 4e-5), (&f.overlay.points, glow::POINTS, 8e-5)] {
                if b.is_empty() { continue; }
                gl.uniform_1_f32(u(self.col, "bias").as_ref(), bias);
                gl.uniform_1_i32(u(self.col, "pt").as_ref(), (k == glow::POINTS) as i32);
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.dyn_vbo));
                gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(b), glow::STREAM_DRAW);
                gl.draw_arrays(k, 0, b.len() as i32 / 7);
            }
            gl.disable(glow::DEPTH_TEST);
            if let (true, Some(k)) = (sel, self.mask) {
                gl.use_program(Some(self.edge));
                gl.bind_texture(glow::TEXTURE_2D, Some(k.1));
                gl.uniform_1_i32(u(self.edge, "tex").as_ref(), 0);
                gl.uniform_2_f32(u(self.edge, "px").as_ref(), 1.0 / w as f32, 1.0 / h as f32);
                gl.bind_vertex_array(Some(self.empty));
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
            }
            gl.depth_mask(true);
            if let Some(ms) = &self.ms {
                gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(ms.fb));
                gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(ms.rfb));
                gl.blit_framebuffer(0, 0, w, h, 0, 0, w, h, glow::COLOR_BUFFER_BIT, glow::NEAREST);
                gl.bind_framebuffer(glow::FRAMEBUFFER, target);
                gl.viewport(x, y, w, h);
                gl.enable(glow::SCISSOR_TEST);
                gl.scissor(x, y, w, h);
                gl.use_program(Some(self.blit));
                gl.bind_texture(glow::TEXTURE_2D, Some(ms.tex));
                gl.uniform_1_i32(u(self.blit, "tex").as_ref(), 0);
                gl.bind_vertex_array(Some(self.empty));
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
            }
            gl.bind_vertex_array(None);
            gl.bind_texture(glow::TEXTURE_2D, None);
        }
    }
}

unsafe fn attr(gl: &glow::Context, sizes: &[i32]) {
    let st = sizes.iter().sum::<i32>() * 4;
    let mut o = 0;
    for (i, s) in sizes.iter().enumerate() {
        gl.enable_vertex_attrib_array(i as u32);
        gl.vertex_attrib_pointer_f32(i as u32, *s, glow::FLOAT, false, st, o);
        o += s * 4;
    }
}
