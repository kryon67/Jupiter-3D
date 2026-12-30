use super::*;
use glam::Vec3;
use crate::camera::Camera;

#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct Shot {
    pub frame:u32,
    pub eye:Vec3,
    pub target:Vec3,
    pub fov:f32,
    #[serde(default)] pub cut:bool,
    #[serde(default)] pub name:String,
}

fn validate(track:&mut [Shot])->Result<(),String>{
    if track.len()>100 {return Err("Up to 100 shots".into());}
    track.sort_by_key(|s|s.frame);
    if track.windows(2).any(|w|w[0].frame==w[1].frame){return Err("Use different frames for each shot".into());}
    for k in track {
        if k.frame>anim::MAX || !k.eye.is_finite() || !k.target.is_finite() || k.eye.abs().max_element()>100000. || k.target.abs().max_element()>100000. || k.eye.distance(k.target)<0.001 || !(10.0..=110.).contains(&k.fov) {
            return Err("Check camera coordinates, frame 0–7200 and FOV 10–110".into());
        }
        k.name=k.name.chars().take(40).collect();
    }
    Ok(())
}

pub fn sample(cam:&mut Camera,track:&[Shot],frame:f32){
    if track.is_empty(){return;}
    let i=track.partition_point(|k|k.frame as f32<=frame);
    let a=&track[i.saturating_sub(1)];
    let b=&track[i.min(track.len()-1)];
    let t=if b.cut||a.frame==b.frame {0.}else{((frame-a.frame as f32)/(b.frame-a.frame) as f32).clamp(0.,1.)};
    let t=t*t*(3.-2.*t);
    let u=a.eye-a.target; let v=b.eye-b.target;
    let yaw=u.y.atan2(u.x);
    let delta=v.y.atan2(v.x)-yaw;
    let pitch=|x:Vec3| x.z.atan2(x.truncate().length());
    cam.snap_to(a.target.lerp(b.target,t),u.length()*(1.-t)+v.length()*t,
        yaw+delta.sin().atan2(delta.cos())*t,pitch(u)*(1.-t)+pitch(v)*t,(a.fov*(1.-t)+b.fov*t).to_radians());
}

pub fn tool(ed:&mut Editor,args:&serde_json::Value)->Result<String,String>{
    match args["action"].as_str().unwrap_or("list"){
        "list"=>{},
        "set"|"clear"=>{
            let mut track:Vec<Shot>=if args["action"]=="clear"{vec![]}else{serde_json::from_value(args["shots"].clone()).map_err(|e|e.to_string())?};
            validate(&mut track)?;
            ed.push("Camera sequence");
            if let Some(k)=track.last(){ed.scene.clip.length=ed.scene.clip.length.max(k.frame);}
            ed.scene.shots=track;
        }
        "play"=>{
            if ed.scene.shots.is_empty(){return Err("Add camera shots first".into());}
            ed.enter_anim(); ed.seek(0.); ed.play=true;
        }
        _=>return Err("Use list, set, play or clear".into())
    }
    serde_json::to_string(&ed.scene.shots).map_err(|e|e.to_string())
}

pub fn panel(ctx:&Context,ed:&mut Editor,open:&mut bool){
    if !*open || !ed.anim{return;}
    let mut play=false;
    Window::new("Scenes").collapsible(false).resizable(false).max_height((ctx.screen_rect().height()-64.).max(100.)).open(open).vscroll(true).show(ctx,|ui|{
        ui.set_width((ctx.screen_rect().width()-52.).min(355.));
        let frame=ed.at.round() as u32;
        ui.label(format!("Camera  /  Frame {frame}  /  60 fps"));
        let mut fov=ed.cam.fov.to_degrees();
        if ui.add(Slider::new(&mut fov,10.0..=110.).text("Lens FOV")).changed(){ed.cam.fov=fov.to_radians();}
        ui.horizontal_wrapped(|ui|{
            for (title,cut) in [("Key view",false),("Hard cut",true)] {
                if ui.button(title).clicked(){
                    let mut shots=ed.scene.shots.clone();
                    shots.retain(|k|k.frame!=frame);
                    shots.push(Shot{frame,eye:ed.cam.eye(),target:ed.cam.target,fov,cut,name:format!("Shot {frame}")});
                    match validate(&mut shots){Ok(())=>{ed.push("Capture camera");ed.scene.shots=shots;},Err(e)=>ed.err(e)}
                }
            }
            if ui.button("Play sequence").clicked(){play=true;}
        });
        ui.label(RichText::new("Move the camera, scrub to a frame, then capture a view. Keys glide between shots. Cuts switch instantly.").color(DIM));
        for (i,k) in ed.scene.shots.clone().iter().enumerate(){
            ui.horizontal(|ui|{
                if ui.button(format!("{}  {}",k.frame,k.name)).clicked(){
                    ed.play=false; ed.seek(k.frame as f32); sample(&mut ed.cam,&ed.scene.shots,ed.at);
                }
                if ui.button(if k.cut{"Cut"}else{"Glide"}).clicked(){ed.push("Shot transition");ed.scene.shots[i].cut=!k.cut;}
                if ui.button("Delete").clicked(){ed.push("Delete shot");ed.scene.shots.remove(i);}
            });
        }
    });
    if play {match tool(ed,&serde_json::json!({"action":"play"})){Ok(_)=>*open=false,Err(e)=>ed.err(e)}}
}

#[test]
fn studio_camera_sequence(){
    let mut e=Editor::new(Scene::default());
    let v=serde_json::json!({"action":"set","shots":[{"eye":[0,4,0],"target":[0,0,0],"fov":60,"frame":60},{"eye":[4,0,0],"target":[0,0,0],"fov":40,"frame":0}]});
    tool(&mut e,&v).unwrap();
    sample(&mut e.cam,&e.scene.shots,30.);
    assert!((e.cam.fov.to_degrees()-50.).abs()<0.01);
    e.scene.shots[1].cut=true;
    sample(&mut e.cam,&e.scene.shots,59.);
    assert!(e.cam.eye().distance(Vec3::X*4.)<0.01);
    assert!(tool(&mut e,&serde_json::json!({"action":"set","shots":[v["shots"][0],v["shots"][0]]})).is_err());
    assert_eq!(e.scene.shots.len(),2);
}
