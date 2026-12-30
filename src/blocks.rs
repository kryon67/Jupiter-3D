//! Surface voxels in object space, with shared vertices and hidden faces removed.
use crate::{mesh::Mesh,scene::Scene};
use glam::{IVec3};
use std::{collections::HashMap,sync::Arc};

fn surface(m:&Mesh,n:i32,budget:&mut usize,work:&mut usize)->Result<Mesh,String>{
    let (lo,hi)=m.bounds();
    let h=(hi-lo).max_element()/n as f32;
    if !h.is_finite() || h<=0. {return Err("Degenerate voxel input".into());}
    let mut cells=std::collections::BTreeMap::new();
    for f in &m.faces {
        for tri in m.triangulate_face(f) {
            let [a,b,c]=tri.map(|i|(m.pos[f.v[i] as usize]-lo)/h);
            let uv=tri.map(|i|f.uv[i]);
            let steps=((a.distance(b).max(b.distance(c)).max(c.distance(a))*2.).ceil() as usize).clamp(1,128);
            *work=work.checked_sub((steps+1)*(steps+2)/2).ok_or("Voxel budget exceeded. Use smaller batches or Mesh Code.")?;
            for i in 0..=steps {for j in 0..=steps-i {
                let (x,y)=(i as f32/steps as f32,j as f32/steps as f32);
                let p=(a*(1.-x-y)+b*x+c*y).floor().as_ivec3().clamp(IVec3::ZERO,IVec3::splat(n-1));
                cells.entry(p.to_array()).or_insert((f.mat,uv[0]*(1.-x-y)+uv[1]*x+uv[2]*y));
            }}
        }
    }
    let mut mesh=Mesh::default();
    let mut vertices=HashMap::new();
    let axes=[IVec3::X,IVec3::Y,IVec3::Z];
    for (&key,&(mat,uv)) in &cells {
        let cell=IVec3::from_array(key);
        for axis in 0..3 {for sign in [-1,1] {
            let normal=axes[axis]*sign;
            if cells.contains_key(&(cell+normal).to_array()){continue;}
            *budget=budget.checked_sub(1).ok_or("Voxel output too large. Use fewer parts per build.")?;
            let p=cell+normal.max(IVec3::ZERO);
            let (mut u,mut v)=(axes[(axis+1)%3],axes[(axis+2)%3]);
            if sign<0 {std::mem::swap(&mut u,&mut v);}
            let ids=[p,p+u,p+u+v,p+v].map(|q|*vertices.entry(q).or_insert_with(||mesh.add(lo+q.as_vec3()*h)));
            mesh.face(&ids);
            let f=mesh.faces.last_mut().unwrap();
            f.mat=mat; f.uv.fill(uv);
        }}
    }
    if mesh.faces.is_empty(){return Err("No voxel surface found".into());}
    Ok(mesh)
}

pub fn convert(scene:&mut Scene,old:&HashMap<u64,(Arc<Mesh>,Vec<crate::modifiers::Modifier>)>)->Result<(),String>{
    let ids:Vec<_>=scene.objects.iter().filter(|o|!o.soft() && !o.mesh.faces.is_empty() &&
        !old.get(&o.id).is_some_and(|(m,mods)|Arc::ptr_eq(m,&o.mesh)&&*mods==o.mods)).map(|o|o.id).collect();
    let n=(10000.0/ids.len().max(1) as f32).sqrt().clamp(3.,22.) as i32;
    let (mut budget,mut work)=(100_000,8_000_000);
    let mut changes=vec![];
    for id in ids {
        let o=scene.get(id).unwrap();
        if o.skin.is_some(){return Err("Switch to Mesh Code for skinned geometry.".into());}
        let m=scene.eval(o);
        changes.push((id,surface(&m,n,&mut budget,&mut work)?));
    }
    for (id,m) in changes {
        let o=scene.get_mut(id).unwrap();
        o.mesh=Arc::new(m); o.prim=None; o.mods.clear(); o.smooth_angle=0.; o.mesh_id.clear();
    }
    Ok(())
}

#[test]
fn studio_voxel(){
    let mut s=crate::starter(crate::Start::Cube);
    let mut other=s.objects[0].clone(); other.id=crate::scene::new_id();s.objects.push(other);
    let first=s.objects[0].mesh.clone();
    let old=HashMap::from([(s.objects[0].id,(first.clone(),vec![]))]);
    convert(&mut s,&old).unwrap();
    assert!(Arc::ptr_eq(&s.objects[0].mesh,&first));
    let m=&s.objects[1].mesh;
    assert!(m.faces.len()>6 && m.faces.iter().all(|f|f.v.len()==4&&m.face_normal(f).abs().max_element()>0.99));
}
