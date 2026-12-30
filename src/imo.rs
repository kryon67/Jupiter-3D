use crate::{scene::{Scene,Object},prims::{Prim,build,PrimOpts},agent::{Out,Made,Done}};
use std::{sync::mpsc::{channel,Receiver},time::Duration};
type Job=Receiver<Result<Done,String>>;
#[derive(Default)]
pub struct Link {
    pub open:bool,
    #[cfg(not(target_os="android"))]
    code:String,
    paired:String, allow:bool, info:String, job:Option<Job>,
}
fn send(mut sc:Scene,code:String)->Job {
    let (tx,rx)=channel();
    std::thread::spawn(move||{
        let result=(||->Result<Done,String>{
            sc.unpose();
            let bytes=crate::io::imo_glb(&sc)?;
            if bytes.len()>16<<20 {return Err("Over 16 MiB. Reduce textures or hide some objects.".into());}
            ureq::post("https://imo-ruforma-link.imo-ruforma.workers.dev/v2/send")
                .timeout(Duration::from_secs(55)).set("Content-Type","model/gltf-binary")
                .set("Authorization",&format!("Bearer {code}")).send_bytes(&bytes)
                .map_err(|e|match e {
                    ureq::Error::Status(403 | 409, _) => "Code expired or already used. Check IMO or copy a new code.",
                    ureq::Error::Status(429, _) => "Too many transfers. Wait a moment and paste the code again.",
                    _ => "Transfer failed. Check IMO for a delivery before pairing again.",
                })?;
            Ok(Done{text:"Sent. Return to IMO → MCP → Jupiter 3D to review your meshes.".into(),image:None,what:Made::Text})
        })();
        let _=tx.send(result);
    });
    rx
}
#[test]
fn studio_pair_code_entry() {
    let mut link = Link::default();
    let valid = "0123456789ABCDEF".repeat(2);
    for wrong in ["", "abc", &"x".repeat(32), &"1".repeat(33)] {
        link.pair(wrong);
        assert!(link.paired.is_empty());
    }
    link.pair(&format!("  {valid}\n"));
    assert_eq!(link.paired, valid.to_ascii_lowercase());
    assert!(!link.allow);
    assert!(!link.info.contains(&link.paired));
    link.allow = true;
    link.pair("invalid");
    assert!(link.paired.is_empty() && !link.allow);
}

impl Link {
    pub(crate) fn pair(&mut self, raw: &str) {
        if self.job.is_some() { return; }
        self.paired.clear();
        self.allow = false;
        let code = raw.trim();
        if code.len() == 32 && code.bytes().all(|b| b.is_ascii_hexdigit()) {
            self.paired = code.to_ascii_lowercase();
            self.info.clear();
        } else {
            self.info = "Paste the 32-character pair code.".into();
        }
    }

    pub fn ai(&mut self,sc:&Scene)->Result<Out,String>{
        if !self.allow || self.paired.is_empty() || self.job.is_some(){return Err("Pair via IMO and enable Allow AI for this transfer in Jupiter 3D first.".into());}
        self.allow=false;
        Ok(Out::Later(send(sc.clone(),std::mem::take(&mut self.paired))))
    }
    pub fn panel(&mut self,ctx:&egui::Context,scene:&Scene) {
        let size=ctx.screen_rect().size();
        let result=egui::Modal::new(egui::Id::new("pair IMO")).show(ctx,|ui|{
            ui.set_width((size.x-48.).clamp(195.,320.));
            ui.spacing_mut().interact_size.y=36.;
            egui::ScrollArea::vertical().max_height((size.y-94.).max(80.)).show(ui,|ui|{
                self.ui(ui,scene);
            });
            ui.separator();
            if ui.add_sized([ui.available_width(),36.],egui::Button::new("Close")).clicked(){self.open=false;}
        });
        if result.should_close(){self.open=false;}
    }
    pub fn ui(&mut self,ui:&mut egui::Ui,sc:&Scene){
        ui.set_max_width((ui.ctx().screen_rect().width()-48.).clamp(195.,320.));
        ui.strong("Send to IMO Studio");

        if let Some(job)=&self.job {
            match job.try_recv(){
                Ok(r)=>{self.info=r.map(|d|d.text).unwrap_or_else(|e|e);self.job=None;}
                Err(std::sync::mpsc::TryRecvError::Empty)=>{ui.spinner();ui.ctx().request_repaint_after(Duration::from_millis(200));return;}
                Err(_)=>{self.info="Transfer interrupted".into();self.job=None;}
            }
        }
        if self.paired.is_empty(){
            ui.label("Copy your code in IMO Studio → MCP → Jupiter 3D. No password needed.");
            #[cfg(target_os="android")]
            ui.horizontal_wrapped(|ui| {
                if ui.button("Paste IMO code").clicked() { crate::mobile::ask("pastePair".into()); }
                if ui.button("Type code").clicked() { crate::mobile::ask("pairCode".into()); }
            });
            #[cfg(not(target_os="android"))]
            {
                let input = ui.add(egui::TextEdit::singleline(&mut self.code)
                    .hint_text("Paste IMO code").char_limit(64));
                if input.changed() {
                    self.info.clear();
                    if self.code.trim().len() >= 32 {
                        self.pair(&self.code.clone());
                        if !self.paired.is_empty() { self.code.clear(); }
                    }
                }
                ui.small("One private code per model · 15 minutes");
            }
        }else{
            ui.label("Send visible meshes, textures and animation to this IMO code? The relay stores up to 16 MiB temporarily.");
            ui.checkbox(&mut self.allow,"Allow AI to send once");
            if ui.button("Send to IMO").clicked(){
                self.job=Some(send(sc.clone(),std::mem::take(&mut self.paired)));self.allow=false;self.info="Sending…".into();
            }
            if ui.button("Clear code").clicked(){self.paired.clear();self.allow=false;self.info.clear();}
        }
        ui.label(&self.info);
    }
}

// Uploaded models are split at the original closed shells. The object
// centers are in Jupiter 3D world space and joint origins are object-local.
pub fn rig(sc:&mut Scene,r15:bool){
    if let Ok(parts)=avatar(r15){sc.objects.extend(parts);}
    else{block_fallback(sc,r15);}
}
fn avatar(r15:bool)->Result<Vec<Object>,String>{
    let (bytes,credit):(&[u8],&str)=if r15{
        (include_bytes!("../assets/rigs/dummy-r15.glb"),"Roblox Dummy by JessieJasmines, CC BY 4.0 · separated and rigged · https://sketchfab.com/3d-models/roblox-dummy-120a13fd10ae4829af49fde2bb3f2e46")
    }else{
        (include_bytes!("../assets/rigs/noob-r6.glb"),"Roblox-Noob by Roblox, CC BY 4.0 · separated and rigged · https://sketchfab.com/3d-models/roblox-noob-d5cd875b17d345b78a34d24296af0ceb")
    };
    let mut parts=crate::io::template_parts(bytes)?;
    let ids:std::collections::HashMap<_,_>=parts.iter().map(|o|(o.name.clone(),o.id)).collect();
    for o in &mut parts{
        o.credit=credit.into();
        let n=o.name.as_str();
        let (side,x)=if n.starts_with("Left"){("Left",1.)}else{("Right",-1.)};
        let (parent,point):(String,[f32;3])=match n{
            "Torso"|"LowerTorso"=>continue,
            "UpperTorso"=>("LowerTorso".into(),[0.,0.,2.4]),
            "Head"=>((if r15{"UpperTorso"}else{"Torso"}).into(),[0.,0.,4.]),
            "Left Arm"|"Right Arm"=>("Torso".into(),[x,0.,3.5]),
            "Left Leg"|"Right Leg"=>("Torso".into(),[0.5*x,0.,2.]),
            _ if n.ends_with("UpperArm")=>("UpperTorso".into(),[x,0.,3.55]),
            _ if n.ends_with("LowerArm")=>(format!("{side}UpperArm"),[1.5*x,0.,3.03]),
            _ if n.ends_with("Hand")=>(format!("{side}LowerArm"),[1.5*x,0.,2.27]),
            _ if n.ends_with("UpperLeg")=>("LowerTorso".into(),[0.5*x,0.,2.08]),
            _ if n.ends_with("LowerLeg")=>(format!("{side}UpperLeg"),[0.5*x,0.,1.18]),
            _ if n.ends_with("Foot")=>(format!("{side}LowerLeg"),[0.5*x,0.,0.27]),
            _=>return Err(format!("Unexpected rig part {n}")),
        };
        o.attach=Some(*ids.get(&parent).ok_or("Missing rig parent")?);
        o.joint=glam::Vec3::from(point)-o.pos;
    }
    Ok(parts)
}

fn block_fallback(sc:&mut Scene,r15:bool){

    let mut part=|name:&str,size:[f32;3],pos:[f32;3],parent:Option<u64>,joint:[f32;3],color:[f32;4]|{
        let mut o=Object::new(name,build(Prim::Cube,&PrimOpts{size:size.into(),..Prim::Cube.defaults()}));
        o.prim=Some(Prim::Cube);o.pos=pos.into();o.joint=joint.into();o.attach=parent;
        o.mats[0].color=color;
        let id=o.id;sc.objects.push(o);id
    };
    let skin=[0.98,0.72,0.39,1.];let shirt=[0.12,0.38,0.8,1.];let pants=[0.08,0.13,0.23,1.];
    let base=if r15{part("LowerTorso",[2.,1.,0.5],[0.,0.,2.25],None,[0.;3],shirt)}
        else{part("Torso",[2.,1.,2.],[0.,0.,3.],None,[0.;3],shirt)};
    let upper=if r15{part("UpperTorso",[2.,1.,1.5],[0.,0.,3.25],Some(base),[0.,0.,-0.75],shirt)}else{base};
    part("Head",[1.25,1.15,1.],[0.,0.,4.5],Some(upper),[0.,0.,-0.5],skin);
    for (side,x) in [("Left",-1.),("Right",1.)]{
        if r15{
            for (limb,end,px,z,parent,col) in [("Arm","Hand",1.5*x,4.,upper,skin),("Leg","Foot",0.5*x,2.,base,pants)]{
                let a=part(&format!("{side}Upper{limb}"),[0.98,1.,0.9],[px,0.,z-0.45],Some(parent),[0.,0.,0.45],col);
                let b=part(&format!("{side}Lower{limb}"),[0.96,0.98,0.8],[px,0.,z-1.3],Some(a),[0.,0.,0.4],col);
                let dy=if end=="Foot"{0.15}else{0.};
                part(&format!("{side}{end}"),[0.96,1.+2.*dy,0.3],[px,-dy,z-1.85],Some(b),[0.,dy,0.15],col);
            }
        }else{
            part(&format!("{side} Arm"),[1.,1.,2.],[1.5*x,0.,3.],Some(base),[-0.5*x,0.,0.5],skin);
            part(&format!("{side} Leg"),[1.,1.,2.],[0.5*x,0.,1.],Some(base),[0.,0.,1.],pants);
        }
    }
}
#[test]
fn studio_avatar_templates(){
    for (r,n) in [(false,6),(true,15)]{
        let mut sc=Scene::default();sc.objects=avatar(r).unwrap();
        assert_eq!(sc.objects.iter().map(|o|o.mesh.tri_count()).sum::<usize>(),if r{2762}else{1066});
        if !r {assert!(sc.objects.iter().all(|o|o.mats[0].tex.is_some()));}
        for o in &sc.objects{
            assert!(o.pos.is_finite() && o.joint.is_finite());
            let mut cursor=o;
            for depth in 0..=n{
                if let Some(id)=cursor.attach{assert!(depth<n);cursor=sc.get(id).unwrap();}else{break;}
            }
            assert_eq!(cursor.name,if r{"LowerTorso"}else{"Torso"});
        }
        assert_eq!(sc.objects.len(),n);
        assert_eq!(sc.objects.iter().filter(|o|o.attach.is_none()).count(),1);
        for o in &sc.objects{if let Some(id)=o.attach{assert!(sc.get(id).is_some());}}
        assert!(crate::io::imo_glb(&sc).unwrap().starts_with(b"glTF"));
    }
}
