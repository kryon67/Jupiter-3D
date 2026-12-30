//! Portable Roblox clips. The project and its current playback pose stay untouched.
use crate::{anim::{self,Key},scene::{Scene,Object}};
use glam::{Quat,Vec3,Mat3};
use rbx_dom_weak::{InstanceBuilder as B,WeakDom,types::{CFrame,Vector3,Matrix3,Enum}};
use std::collections::{HashSet,HashMap,BTreeSet};

fn cf(key:Key,axes:Quat)->CFrame {
    let v=|x:Vec3|Vector3::new(x.x,x.y,x.z);
    let rows=Mat3::from_quat((axes*key.rot*axes.inverse()).normalize()).transpose();
    CFrame::new(v(axes*key.pos),Matrix3::new(v(rows.x_axis),v(rows.y_axis),v(rows.z_axis)))
}
fn axes(o:&Object,classic:bool)->Quat{
    use std::f32::consts::{PI,FRAC_PI_2};
    // Standard R6 motor frames use a rotated basis. R15 uses aligned axes.
    let basis=if classic {match o.name.as_str(){
        "Left Arm"|"Left Leg"=>Quat::from_rotation_y(-FRAC_PI_2),
        "Right Arm"|"Right Leg"=>Quat::from_rotation_y(FRAC_PI_2),
        "Torso"|"Head"=>Quat::from_rotation_x(-FRAC_PI_2)*Quat::from_rotation_z(PI),
        _=>Quat::IDENTITY,
    }}else{Quat::IDENTITY};
    basis.inverse()*Quat::from_rotation_x(-FRAC_PI_2)
}

fn encode(scene:&Scene,name:&str)->Result<(Vec<u8>,usize),String>{
    let mut tracks=Vec::new();
    let mut included=HashSet::new();
    let mut names=HashSet::new();
    let by_id:HashMap<_,_>=scene.objects.iter().map(|o|(o.id,o)).collect();
    let mut times=BTreeSet::from([0,scene.clip.length]);
    for part in scene.objects.iter().filter(|o|!o.keys.is_empty()){
        let mut path=Vec::new();
        let mut cur=part;
        while !included.contains(&cur.id){
            if path.len()>=64 || path.iter().any(|p:&&Object|p.id==cur.id){return Err("Check the rig for circular or very deep attachments.".into());}
            if cur.name.trim().is_empty() || !names.insert(cur.name.as_str()){return Err("Give each animated part a unique name.".into());}
            path.push(cur);
            let Some(parent)=cur.attach else {break};
            cur=*by_id.get(&parent).ok_or("An animated part has a missing parent.")?;
        }
        for o in path.into_iter().rev(){included.insert(o.id);tracks.push(o);}
        for key in &part.keys{
            if !key.pos.is_finite() || !key.rot.is_normalized() || key.f>anim::MAX {return Err("Check animation transforms and key times.".into());}
            if !key.scale.abs_diff_eq(Vec3::ONE,0.0001){return Err("Roblox poses cannot store scale keys. Use GLB or remove scale changes.".into());}
            times.insert(key.f);
        }
        for pair in part.keys.windows(2){
            if pair[0].f>=pair[1].f{return Err("Key times must increase.".into());}
            if pair[0].ease!=anim::Ease::Linear {
                times.extend(pair[0].f+1..pair[1].f);
            }
        }
    }
    if tracks.is_empty(){return Err("Select a part and tap Key before saving.".into());}
    if times.len().saturating_mul(tracks.len()+1)>60000{return Err("Too many poses for one export. Shorten the clip.".into());}
    let classic=names.contains("Torso") && scene.objects.iter().any(|o|o.name=="Left Arm");
    let root_needed=(classic || names.contains("LowerTorso")) && !names.contains("HumanoidRootPart");
    let mut dom=WeakDom::new(B::new("DataModel"));
    let seq=dom.insert(dom.root_ref(),B::new("KeyframeSequence").with_name(name)
        .with_property("Loop",scene.clip.looped).with_property("Priority",Enum::from_u32(2)));
    for &frame in &times{
        let k=dom.insert(seq,B::new("Keyframe").with_name("Keyframe").with_property("Time",frame as f32/anim::FPS));
        let root=if root_needed{dom.insert(k,B::new("Pose").with_name("HumanoidRootPart")
            .with_property("CFrame",cf(Key::default(),Quat::IDENTITY)).with_property("Weight",0f32))}else{k};
        let mut refs=HashMap::new();
        for o in &tracks{
            let parent=o.attach.and_then(|id|refs.get(&id).copied()).unwrap_or(root);
            let pose=dom.insert(parent,B::new("Pose").with_name(o.name.as_str())
                .with_property("CFrame",cf(anim::sample(&o.keys,frame as f32),axes(o,classic)))
                .with_property("Weight",if o.keys.is_empty(){0f32}else{1f32}));
            refs.insert(o.id,pose);
        }
    }
    let mut bytes=Vec::new();
    rbx_binary::to_writer(&mut bytes,&dom,&[seq]).map_err(|e|e.to_string())?;
    Ok((bytes,times.len()))
}

impl crate::App{
    pub(crate) fn save_keyframes(&mut self,ctx:&egui::Context){
        if self.download.is_some(){return;}
        if !self.ed.scene.objects.iter().any(|o|!o.keys.is_empty()){self.ed.err("Select a part and tap Key before saving.");return;}
        let name=self.ed.path.as_ref().and_then(|p|p.file_stem()).and_then(|s|s.to_str()).unwrap_or("Animation").to_owned();
        let Some(path)=crate::files::target(&format!("{name}-Keyframes"),"rbxm") else{return};
        let (tx,rx)=std::sync::mpsc::channel();
        self.download=Some(rx);
        let sc=self.ed.scene.clone();
        let wake=ctx.clone();
        let _=std::thread::Builder::new().name("keyframes".into()).spawn(move||{
            let res=encode(&sc,&name).and_then(|(bytes,count)|{
                std::fs::write(&path,bytes).map_err(|e|e.to_string())?;
                Ok((path,format!("KeyframeSequence · {count} frames")))
            });
            let _=tx.send(res);
            wake.request_repaint();
        });
    }
}
#[test]
fn studio_keyframe_file(){
    use rbx_dom_weak::types::Variant;
    for (r15,limb) in [(false,"Right Arm"),(true,"LeftHand")]{
        let mut s=crate::starter(if r15{crate::Start::R15}else{crate::Start::R6});
        assert!(encode(&s,"Wave").is_err());
        let part=s.objects.iter_mut().find(|o|o.name==limb).unwrap();
        part.keys=vec![Key::default(),Key{f:60,pos:Vec3::Z,rot:Quat::from_rotation_x(0.5),..Default::default()}];
        let (bytes,count)=encode(&s,"Wave").unwrap();
        let dom=rbx_binary::from_reader(&bytes[..]).unwrap();
        let seq=dom.get_by_ref(dom.root().children()[0]).unwrap();
        assert_eq!(seq.class.as_str(),"KeyframeSequence");
        assert_eq!(seq.children().len(),count);
        let k=dom.get_by_ref(seq.children()[60]).unwrap();
        assert_eq!(k.properties.get(&"Time".into()),Some(&Variant::Float32(1.)));
        let mut pose=dom.get_by_ref(k.children()[0]).unwrap();
        assert_eq!(pose.name,"HumanoidRootPart");
        while !pose.children().is_empty(){pose=dom.get_by_ref(pose.children()[0]).unwrap();}
        assert_eq!(pose.name,limb);
        assert!(matches!(pose.properties.get(&"CFrame".into()),Some(Variant::CFrame(c)) if c.position.y>0.99));
    }
}
