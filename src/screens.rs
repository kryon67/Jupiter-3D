//! Jupiter 3D main menu.
use crate::theme::*;
use egui::*;
use egui_phosphor::regular as ph;

pub fn logo(p:&Painter, tex:TextureId, r:Rect, _reveal:f32, _time:f32, _tint:Color32){
    p.image(tex,r,Rect::from_min_max(Pos2::ZERO,pos2(1.,1.)),Color32::WHITE);
}

#[derive(Clone, PartialEq, Debug)]
pub enum MenuAct { New(Start,crate::scene::Language), Open, Import, Recent(String), Settings, Link, About, Update, Quit }
#[derive(Clone, Copy, PartialEq, Debug)]
#[allow(dead_code)]
pub enum Start { Cube, Empty, Sculpt, Dummy, R6, R15 }

#[derive(Default)]
pub struct Starters {
    pub plain: bool,
    pub choosing:Option<Start>,
    images:std::collections::HashMap<String,Option<TextureHandle>>,
    pending:Option<std::sync::mpsc::Receiver<(String,Option<ColorImage>)>>,
    page:usize,
    frames: Option<[std::sync::Arc<crate::render::Frame>; 4]>,
}
impl Starters {
    pub fn clear(&mut self) { self.choosing=None; self.frames=None; self.images.clear(); self.pending=None; self.page=0; }
    fn thumbnail(&mut self,ctx:&Context,path:&str)->Option<TextureId> {
        if let Some(rx)=&self.pending {
            match rx.try_recv(){
                Ok((name,picture))=>{
                    self.images.insert(name,picture.map(|img|ctx.load_texture("project",img,TextureOptions::LINEAR)));
                    self.pending=None;
                    ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected)=>self.pending=None,
                _=>{}
            }
        }
        if self.pending.is_none() && !self.images.contains_key(path) {
            let (tx,rx)=std::sync::mpsc::channel();
            self.pending=Some(rx);
            let f=path.to_owned();
            let wake=ctx.clone();
            self.images.insert(f.clone(),None);
            let _=std::thread::Builder::new().stack_size(12<<20).name("project-preview".into()).spawn(move||{
                let picture=std::panic::catch_unwind(||{
                    static SERIAL:std::sync::Mutex<()>=std::sync::Mutex::new(());
                    let _lock=SERIAL.lock().ok()?;
                    if std::fs::metadata(&f).ok()?.len()>24*1024*1024 {return None;}
                    let scene=crate::scene::Scene::load(std::path::Path::new(&f)).ok()?;
                    if scene.objects.iter().map(|o|o.mesh.faces.len()).sum::<usize>()>300_000 {return None;}
                    let mut e=crate::editor::Editor::new(scene);
                    e.grid=false;
                    e.sel.clear();
                    e.cam.view(-1.05,0.38);
                    e.frame_all();
                    for _ in 0..100 {if !e.cam.tick(0.05){break;}}
                    let mut frame=e.frame();
                    frame.outline=false;
                    Some(crate::soft::picture_at(&frame,224,140,false))
                }).ok().flatten();
                let _=tx.send((f,picture));
                wake.request_repaint();
            });
        }
        self.images.get(path)?.as_ref().map(|t|t.id())
    }
    fn preview(&mut self, index:usize, p:&Painter, rect:Rect, rd:&Option<std::sync::Arc<std::sync::Mutex<crate::render::Renderer>>>) {
        use egui_glow::glow::HasContext;
        let Some(rd)=rd.clone() else {return};
        let plain=self.plain;
        let frames=self.frames.get_or_insert_with(|| [Start::Empty,Start::Dummy,Start::R6,Start::R15].map(|start| {
            let mut ed=crate::editor::Editor::new(crate::starter(start));
            ed.scene.sky.plain=plain;
            ed.grid=false;
            if start!=Start::Empty {
                if start==Start::Dummy {if let Ok(objects)=crate::io::dummy() {ed.insert(objects,"Dummy",Some(2.));}}
                ed.sel.clear();
                ed.cam.view(-1.23,0.13);
                ed.frame_all();
                for _ in 0..80 { if !ed.cam.tick(0.05) {break;} }
                ed.cam.dist*=0.91;
            } else {
                ed.cam.pitch=0.14;
                ed.cam.dist=14.;
            }
            std::sync::Arc::new(ed.frame())
        }));
        let frame=frames[index].clone();
        let scale=p.ctx().pixels_per_point();
        let r=Rect::from_min_size(pos2((rect.min.x*scale).round()/scale,(rect.min.y*scale).round()/scale),vec2((rect.width()*scale).floor()/scale,(rect.height()*scale).floor()/scale));
        p.add(egui::PaintCallback{rect:r,callback:std::sync::Arc::new(egui_glow::CallbackFn::new(move |info, painter| {
            let v=info.viewport_in_pixels();
            let target=painter.intermediate_fbo().or_else(||unsafe {painter.gl().get_parameter_framebuffer(egui_glow::glow::DRAW_FRAMEBUFFER_BINDING)});
            rd.lock().unwrap().paint(painter.gl(),&frame,[v.left_px,v.from_bottom_px,v.width_px,v.height_px],target);
        }))});
    }
}

pub fn menu(ui: &mut Ui, tex: TextureId, _t: f32, recent: &[String], cards:&mut Starters, rd:&Option<std::sync::Arc<std::sync::Mutex<crate::render::Renderer>>>) -> Option<MenuAct> {
    let r = ui.max_rect();
    let p = ui.painter().clone();
    p.rect_filled(r, 0.0, BG);
    let sky=ui.ctx().data(|d|d.get_temp::<TextureHandle>(Id::new("sky"))).unwrap_or_else(||{
        let im=image::load_from_memory(include_bytes!("../assets/bg.jpg")).unwrap().to_rgba8();
        let h=ui.ctx().load_texture("sky",ColorImage::from_rgba_unmultiplied([im.width() as usize,im.height() as usize],&im),TextureOptions::LINEAR);
        ui.ctx().data_mut(|d|d.insert_temp(Id::new("sky"),h.clone()));
        h
    });
    cover(&p,sky.id(),sky.size_vec2(),r);
    let narrow = r.width() < 520.0;
    let low = r.height() < 480.0;
    let mut out = None;
    let button = |ui: &mut Ui, rc: Rect, id: &str| {
        let q = ui.interact(rc, ui.id().with(id), Sense::click());
        if q.hovered() { ui.ctx().set_cursor_icon(CursorIcon::PointingHand); }
        q
    };
    let pad = if narrow { 12.0 } else { (r.width()*0.06).min(72.) };
    let width = (r.width() - 2.0 * pad).min(1050.0);
    let x = r.center().x - width * 0.5;
    let top = r.top() + if low {26.} else {34.};
    let red = HOT;
    let header = Rect::from_min_size(r.min, vec2(r.width(), 2.*(top-r.top())));
    p.rect_filled(header, 0.0, Color32::from_rgba_unmultiplied(12,9,16,190));
    p.line_segment([header.left_bottom(),header.right_bottom()],Stroke::new(1.,Color32::from_white_alpha(26)));
    logo(&p, tex, Rect::from_center_size(pos2(x+20.0,top),Vec2::splat(40.0)),1.0,0.0,TEXT);
    let labels = width > if crate::files::MOBILE { 850.0 } else { 950.0 };
    if width > 545.0 {
        p.text(pos2(x+48.0,top),Align2::LEFT_CENTER,"JUPITER 3D",wide(if labels {14.0} else {11.0}),TEXT);
    }
    let actions = [(ph::FOLDER_OPEN,"Abrir",MenuAct::Open),(ph::DOWNLOAD_SIMPLE,"Importar",MenuAct::Import),(ph::PLUGS_CONNECTED,"IA",MenuAct::Link),(ph::GEAR_SIX,"Ajustes",MenuAct::Settings),(ph::INFO,"Créditos",MenuAct::About),(ph::ARROWS_CLOCKWISE,"Actualizar",MenuAct::Update),(ph::POWER,"Salir",MenuAct::Quit)];
    let n = if crate::files::MOBILE {6} else {7};
    let stride = if labels { ((width-225.0)/n as f32).min(96.0) } else { ((width-48.0)/n as f32).min(42.0) };
    for (i,(icon,title,action)) in actions.into_iter().take(n).enumerate() {
        let b = Rect::from_min_size(pos2(x+width-stride*(n-i) as f32,top-20.0),vec2(stride-3.0,40.0));
        let q = button(ui,b,title).on_hover_text(title);
        block(&p,b,if q.hovered(){HOVER}else if i==0 {MAIN}else{RAISED},q.is_pointer_button_down_on());
        glyph(&p, if labels { b.left_center()+vec2(16.0,0.0) } else {b.center()},icon,19.0,TEXT);
        if labels { p.text(b.left_center()+vec2(31.0,0.0),Align2::LEFT_CENTER,title,font(12.0),TEXT); }
        if q.clicked() { out=Some(action); }
    }
    let bottom = r.bottom()-if low {56.0} else {72.0};
    let columns = width>510.;
    let panel=Rect::from_min_max(pos2(x-8.,header.bottom()+7.),pos2(x+width+8.,bottom-5.));
    p.rect_filled(panel,16.,Color32::from_rgba_unmultiplied(18,14,24,186));
    p.rect_stroke(panel,16.,Stroke::new(1.,Color32::from_white_alpha(28)),StrokeKind::Inside);
    let body_w = if columns { width*0.52 } else { width.min(740.0) };
    let left = if columns {x} else {r.center().x-body_w*0.5};
    let h = (bottom-header.bottom()).max(60.0);
    let y = header.bottom()+if low {52.0} else {68.0};
    if body_w>355. {
        p.text(pos2(left,y-23.),Align2::LEFT_CENTER,"Nuevo proyecto",bold(if low {15.} else {18.}),TEXT);
    }
    let sw=if body_w>355. { (body_w*0.23).clamp(78.,116.) } else { (body_w-6.)*0.5 };
    for (i,(plain,title)) in [(true,"Clásico"),(false,"Realista")].into_iter().enumerate() {
        let rect=Rect::from_min_size(pos2(left+body_w-sw-(1-i) as f32*(sw+6.),y-40.),vec2(sw,33.));
        let q=button(ui,rect,title);
        if q.clicked() && cards.plain!=plain { cards.plain=plain; cards.clear(); }
        let on=cards.plain==plain;
        p.rect_filled(rect,10.,if on {MAIN} else if q.hovered(){HOVER}else{PANEL});
        p.text(rect.center(),Align2::CENTER_CENTER,title,bold(13.),Color32::WHITE);
    }
    let cw = (body_w-12.0)*0.5;
    let reserve = if !columns && !recent.is_empty() && h>158.0 {94.0} else {0.0};
    let ch = (bottom-y-14.0-reserve).clamp(52.0,340.0);
    let row_h=(ch-6.)*0.5;
    let compact_card=row_h<87. && cw>135.;
    for (i,(st,title)) in [(Start::Empty,"Escena vacía"),(Start::Dummy,"Con personaje"),
        (Start::R6,"R6 · Noob"),(Start::R15,"R15 · Dummy")].into_iter().enumerate() {
        let b=Rect::from_min_size(pos2(left+(i%2) as f32*(cw+12.),y+(i/2) as f32*(row_h+6.)),vec2(cw,row_h));
        let q = button(ui,b,title);
        let accent = if i==0 {red} else {DIM};
        block(&p,b,if q.hovered(){HOVER}else{RAISED},q.is_pointer_button_down_on());
        if q.hovered(){glass(&p,b);}
        let clip=p.with_clip_rect(b.shrink(2.));
        let label_h=if row_h<62.{17.}else{24.};
        let preview=if compact_card {
            Rect::from_min_size(b.min+vec2(3.,3.),vec2((cw*0.34).min(row_h*1.3),row_h-6.))
        }else{Rect::from_min_max(b.min+vec2(3.,3.),b.max-vec2(3.,label_h))};
        if preview.height()>5. {cards.preview(i,&clip,preview,rd);}
        let row=if compact_card {pos2(preview.right()+5.,b.center().y)}else{b.left_bottom()+vec2(6.,-label_h*0.5)};
        let space=b.right()-row.x;
        let label=if space<115. && i<2 {["Vacía","Muñeco"][i]}else{title};
        clip.text(row,Align2::LEFT_CENTER,label,bold(if space<110.{11.}else if space<150.{12.}else{14.}),TEXT);
        if space>175. {glyph(&clip,pos2(b.right()-14.,row.y),ph::PLUS,16.,accent);}
        if q.clicked() { cards.choosing=Some(st); }
    }
    let rx = if columns {left+body_w+24.0} else {left};
    let ry = if columns {y} else {y+ch+40.0};
    if columns {
        p.line_segment([pos2(rx-12.,y-35.),pos2(rx-12.,bottom-16.)],Stroke::new(1.,LINE));
        if recent.is_empty(){
            p.text(pos2(rx,ry-20.),Align2::LEFT_CENTER,"Recientes",bold(15.),TEXT);
            for (i,(label,action)) in [("Abrir proyecto",MenuAct::Open),("Importar modelo",MenuAct::Import),("Conectar IA",MenuAct::Link)].into_iter().enumerate(){
                let b=Rect::from_min_size(pos2(rx,ry+40.*i as f32),vec2(x+width-rx,36.));
                if b.bottom()>bottom-7. {break;}
                let q=button(ui,b,label);
                p.rect_filled(b,9.,if q.hovered(){HOVER}else{RAISED});
                p.text(b.left_center()+vec2(12.,0.),Align2::LEFT_CENTER,label,bold(13.),TEXT);
                if q.clicked(){out=Some(action);}
            }
        }
    }
    if !recent.is_empty() && ry+32.0<=bottom {
        let w=if columns {x+width-rx} else {body_w};
        let rows=if columns {((bottom-ry)/68.).floor().clamp(1.,4.) as usize} else {1};
        let pages=recent.len().div_ceil(rows);
        cards.page=cards.page.min(pages-1);
        p.text(pos2(rx,ry-20.),Align2::LEFT_CENTER,"Recientes",bold(14.),TEXT);
        if pages>1 {
            let nav=Rect::from_min_size(pos2(rx+w-72.,ry-37.),vec2(72.,32.));
            if button(ui,nav,"Next projects").clicked(){cards.page=(cards.page+1)%pages;}
            p.rect_filled(nav,9.,RAISED);
            p.text(nav.center(),Align2::CENTER_CENTER,format!("{} / {}  >",cards.page+1,pages),bold(13.),TEXT);
        }
        let rh=((bottom-ry)/rows as f32).min(88.);
        for (i,f) in recent.iter().skip(cards.page*rows).take(rows).enumerate() {
            let b=Rect::from_min_size(pos2(rx,ry+i as f32*rh),vec2(w,rh-4.));
            let q=button(ui,b,f);
            p.rect_filled(b,10.,if q.hovered(){HOVER}else{RAISED});
            let thumb=Rect::from_min_size(b.min+vec2(3.,3.),vec2(((b.height()-6.)*1.6).min(w*0.48),b.height()-6.));
            if let Some(id)=cards.thumbnail(ui.ctx(),f){
                p.image(id,thumb,Rect::from_min_max(Pos2::ZERO,pos2(1.,1.)),Color32::WHITE);
            }else{glyph(&p,thumb.center(),ph::CUBE,18.,DIM);}
            let name=std::path::Path::new(f).file_stem().and_then(|s|s.to_str()).unwrap_or(f);
            let label=pos2(thumb.right()+9.,b.center().y);
            p.with_clip_rect(b.shrink(3.)).text(label,Align2::LEFT_CENTER,name,bold(13.),TEXT);
            if q.clicked(){out=Some(MenuAct::Recent(f.clone()));}
        }
    }
    p.rect_filled(Rect::from_min_max(pos2(r.left(),bottom),r.max),0.0,Color32::from_rgba_unmultiplied(10,8,14,200));
    let apps: [(&str,&str,&[u8]);2] = [
        ("Jupiter Studio","https://github.com/kryon67/Jupiter",include_bytes!("../assets/studio.webp")),
        ("Basado en RuForma","https://github.com/imnotnathan99-dev/RuForma-Studio",include_bytes!("../assets/ruforma.webp"))
    ];
    let span=width.min(410.0);
    for (i,(title,url,bytes)) in apps.into_iter().enumerate() {
        let id=Id::new(("app-logo",title));
        let texture=ui.ctx().data(|d|d.get_temp::<TextureHandle>(id)).unwrap_or_else(|| {
            let im=image::load_from_memory(bytes).unwrap().thumbnail(128,128).to_rgba8();
            let h=ui.ctx().load_texture(title,ColorImage::from_rgba_unmultiplied([im.width() as usize,im.height() as usize],&im),TextureOptions::LINEAR);
            ui.ctx().data_mut(|d|d.insert_temp(id,h.clone()));
            h
        });
        let b=Rect::from_min_size(pos2(r.center().x-span*0.5+span*0.5*i as f32,bottom+5.0),vec2(span*0.5-4.0,r.bottom()-bottom-10.0));
        let q=button(ui,b,title).on_hover_text(url);
        if q.hovered(){p.rect_filled(b,9.0,HOVER);}
        let icon=Rect::from_center_size(b.left_center()+vec2(26.0,0.0),Vec2::splat(if low {36.0} else {44.0}));
        p.image(texture.id(),icon,Rect::from_min_max(Pos2::ZERO,pos2(1.0,1.0)),Color32::WHITE);
        p.with_clip_rect(b).text(b.left_center()+vec2(54.0,0.0),Align2::LEFT_CENTER,title,font(if width<320.0 {10.0} else if width<410.0 {12.0} else {14.0}),TEXT);
        if q.clicked(){ui.ctx().open_url(OpenUrl {url:url.to_owned(),new_tab:true});}
    }
    if let Some(st)=cards.choosing {
        use crate::scene::Language;
        let mut cancel=false;
        let response=egui::Modal::new(Id::new("project-language")).show(ui.ctx(),|ui|{
            let w=(ui.ctx().screen_rect().width()-52.).clamp(210.,480.);
            ui.set_width(w);
            ui.horizontal(|ui|{
                ui.label(RichText::new(match st {Start::R6=>"R6 · Noob",Start::R15=>"R15 · Dummy",_=>"Nuevo proyecto"}).font(bold(18.)).color(TEXT));
                ui.with_layout(Layout::right_to_left(Align::Center),|ui|{ cancel=ui.button("Cancelar").clicked(); });
            });
            ui.label("Lenguaje que usará la IA para construir");
            ui.add_space(5.);
            ui.spacing_mut().item_spacing=vec2(6.,6.);
            let options:[(&str,Option<Language>,&[u8]);4]=[
                ("Python",Some(Language::Python),include_bytes!("../assets/ui/python.jpg")),
                ("Rhai",Some(Language::Rhai),&[]),
                ("C++",None,include_bytes!("../assets/ui/cpp.jpg")),
                ("Rust",None,include_bytes!("../assets/ui/rust.jpg")),
            ];
            for pair in options.chunks(2){
                ui.horizontal(|ui|{
                    for &(label,lang,bytes) in pair{
                        let (b,q)=ui.allocate_exact_size(vec2((w-6.)*0.5,56.),if lang.is_some(){Sense::click()}else{Sense::hover()});
                        let p=ui.painter();
                        p.rect_filled(b,10.,if q.hovered()&&lang.is_some(){HOVER}else{RAISED});
                        let icon=Rect::from_center_size(b.left_center()+vec2(23.,0.),Vec2::splat(33.));
                        if !bytes.is_empty(){
                            let id=Id::new(("lang",label));
                            let im=ui.ctx().data(|d|d.get_temp::<TextureHandle>(id)).unwrap_or_else(||{
                                let img=image::load_from_memory(bytes).unwrap().to_rgba8();
                                let h=ui.ctx().load_texture(label,ColorImage::from_rgba_unmultiplied([img.width() as usize,img.height() as usize],&img),TextureOptions::LINEAR);
                                ui.ctx().data_mut(|d|d.insert_temp(id,h.clone())); h
                            });
                            p.image(im.id(),icon,Rect::from_min_max(Pos2::ZERO,pos2(1.,1.)),if lang.is_some(){Color32::WHITE}else{Color32::GRAY});
                        }else{p.text(icon.center(),Align2::CENTER_CENTER,"{}",bold(21.),RED);}
                        p.text(b.left_center()+vec2(46.,-8.),Align2::LEFT_CENTER,label,bold(13.),if lang.is_some(){TEXT}else{DIM});
                        p.text(b.left_center()+vec2(46.,10.),Align2::LEFT_CENTER,if lang.is_some(){"Elegir"}else{"No disponible"},font(if w<325.{9.}else{11.}),DIM);
                        if let Some(lang)=lang{if q.clicked(){out=Some(MenuAct::New(st,lang));cards.choosing=None;}}
                    }
                });
            }
            if ui.add_sized([w,32.],Button::new("Auto  /  Python + Rhai")).clicked(){out=Some(MenuAct::New(st,Language::Auto));cards.choosing=None;}
        });
        if cancel || response.should_close() {cards.choosing=None;}
    }
    ui.ctx().request_repaint();
    out
}

