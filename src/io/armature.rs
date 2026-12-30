//! Convert glTF node-local motion to the editor's rest-relative keys.
use super::*;
use crate::{
    anim::{Ease, Key, FPS, MAX},
    rig::{Bone, Pull, Skin},
};
use gltf::animation::{util::ReadOutputs, Interpolation};

pub(super) struct Rig {
    pub nodes: HashMap<usize, Object>,
    parents: HashMap<usize, usize>,
    world: HashMap<usize, Mat4>,
}
fn convert(m: Mat4) -> Mat4 {
    to_z() * m * to_z().inverse()
}

impl Rig {
    pub fn read(doc: &gltf::Document, _bufs: &[gltf::buffer::Data]) -> Res<Self> {
        let mut parents = HashMap::new();
        let mut world = HashMap::new();
        let mut nodes = HashMap::new();
        let mut visit = Vec::new();
        if let Some(sc) = doc.default_scene().or_else(|| doc.scenes().next()) {
            visit.extend(sc.nodes().map(|n| (n, Mat4::IDENTITY)));
        }
        let mut needed = std::collections::HashSet::new();
        while let Some((node, parent)) = visit.pop() {
            let w = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
            if world.insert(node.index(), w).is_some() {
                return Err("Repeated node in glTF scene".into());
            }
            for child in node.children() {
                parents.insert(child.index(), node.index());
                visit.push((child, w));
            }
            if let Some(s) = node.skin() {
                needed.extend(s.joints().map(|j| j.index()));
            }
        }
        if let Some(clip) = doc.animations().next() {
            for c in clip.channels() {
                let n = c.target().node();
                if n.mesh().is_none() {
                    needed.insert(n.index());
                }
            }
        }
        for i in needed.clone() {
            let mut next = i;
            while let Some(&p) = parents.get(&next) {
                if !needed.insert(p) {
                    break;
                }
                next = p;
            }
        }
        for n in doc.nodes().filter(|n| needed.contains(&n.index())) {
            let Some(&w) = world.get(&n.index()) else {
                continue;
            };
            let mut b = Object::new(n.name().unwrap_or("Joint"), Mesh::default());
            b.set_mat(convert(w));
            let tip = n
                .children()
                .filter_map(|c| world.get(&c.index()))
                .map(|p| to_z().transform_point3(p.w_axis.truncate()) - b.pos)
                .find(|v| v.length_squared() > 1e-9)
                .unwrap_or(Vec3::Z * 0.1);
            b.bone = Some(b.quat().inverse() * tip);
            nodes.insert(n.index(), b);
        }
        let ids: HashMap<_, _> = nodes.iter().map(|(i, o)| (*i, o.id)).collect();
        for (i, b) in &mut nodes {
            b.attach = parents.get(i).and_then(|p| ids.get(p)).copied();
        }
        Ok(Self {
            nodes,
            parents,
            world,
        })
    }
    pub fn bind(
        &self,
        n: &gltf::Node,
        o: &mut Object,
        weights: Vec<Pull>,
        bufs: &[gltf::buffer::Data],
    ) -> Res<()> {
        o.attach = self
            .nodes
            .get(&n.index())
            .or_else(|| self.parents.get(&n.index()).and_then(|p| self.nodes.get(p)))
            .map(|b| b.id);
        let Some(s) = n.skin() else { return Ok(()) };
        let joints: Vec<_> = s.joints().map(|j| j.index()).collect();
        if joints.is_empty() || joints.len() > u16::MAX as usize {
            return Err("Invalid joint count".into());
        }
        let inv = o.mat().inverse();
        let mut bones = Vec::new();
        for j in &joints {
            let b = self.nodes.get(j).ok_or("Missing joint in selected scene")?;
            let a = inv.transform_point3(b.pos);
            let tip = a + inv.transform_vector3(b.quat() * b.bone.unwrap());
            bones.push(Bone {
                id: b.id,
                a,
                b: tip,
                r: a.distance(tip).max(0.01) * 0.4,
                up: self
                    .parents
                    .get(j)
                    .and_then(|p| joints.iter().position(|i| i == p))
                    .map(|i| i as u16),
            });
        }
        let bind: Vec<_> = s
            .reader(|b| bufs.get(b.index()).map(|v| &v[..]))
            .read_inverse_bind_matrices()
            .map(|iter| {
                iter.map(|m| convert(Mat4::from_cols_array_2d(&m)))
                    .collect()
            })
            .unwrap_or_else(|| vec![Mat4::IDENTITY; joints.len()]);
        if bind.len() != bones.len()
            || bind.iter().any(|m| !m.is_finite())
            || weights.len() != o.mesh.pos.len()
        {
            return Err("Invalid skin data".into());
        }
        o.skin = Some(Arc::new(Skin {
            bones,
            weights,
            bind,
        }));
        Ok(())
    }
    pub fn animate(
        &self,
        doc: &gltf::Document,
        bufs: &[gltf::buffer::Data],
        index: usize,
        o: &mut Object,
    ) -> Res<()> {
        let Some(clip) = doc.animations().next() else {
            return Ok(());
        };
        let parent = self
            .parents
            .get(&index)
            .and_then(|i| self.world.get(i))
            .copied()
            .unwrap_or(Mat4::IDENTITY);
        let mut tracks = Vec::new();
        let mut frames = std::collections::BTreeSet::new();
        let mut rest = None;
        for ch in clip
            .channels()
            .filter(|c| c.target().node().index() == index)
        {
            let reader = ch.reader(|b| bufs.get(b.index()).map(|v| &v[..]));
            let times: Vec<f32> = reader.read_inputs().ok_or("Missing key times")?.collect();
            if times.is_empty()
                || times.windows(2).any(|x| x[1] <= x[0])
                || times.iter().any(|t| !t.is_finite() || *t < 0.0)
            {
                return Err("Invalid key times".into());
            }
            let (axis, values): (usize, Vec<glam::Vec4>) = match reader
                .read_outputs()
                .ok_or("Missing animation values")?
            {
                ReadOutputs::Translations(v) => (0, v.map(|p| Vec3::from(p).extend(0.)).collect()),
                ReadOutputs::Rotations(v) => (1, v.into_f32().map(glam::Vec4::from).collect()),
                ReadOutputs::Scales(v) => (2, v.map(|p| Vec3::from(p).extend(0.)).collect()),
                _ => continue,
            };
            let mode = ch.sampler().interpolation();
            let cubic = mode == Interpolation::CubicSpline;
            if values.len() != times.len() * if cubic { 3 } else { 1 } {
                return Err("Incomplete animation track".into());
            }
            for t in &times {
                let f = ((*t * FPS).round() as u32).min(MAX);
                frames.insert(f);
                if mode == Interpolation::Step && f > 0 {
                    frames.insert(f - 1);
                }
            }
            if cubic {
                frames.extend((0..=((*times.last().unwrap() * FPS) as u32).min(MAX)).step_by(2));
            }
            rest = Some(ch.target().node().transform().decomposed());
            tracks.push((axis, times, values, mode));
        }
        let Some((p, r, s)) = rest else { return Ok(()) };
        for f in frames {
            let t = f as f32 / FPS;
            let (mut pos, mut rot, mut scale) = (Vec3::from(p), Quat::from_array(r), Vec3::from(s));
            for (axis, times, v, mode) in &tracks {
                let i = times.partition_point(|x| *x <= t).saturating_sub(1);
                let j = (i + 1).min(times.len() - 1);
                let dt = times[j] - times[i];
                let a = if dt > 0. {
                    ((t - times[i]) / dt).clamp(0., 1.)
                } else {
                    0.
                };
                let value = match mode {
                    Interpolation::Step => v[i],
                    Interpolation::CubicSpline => {
                        let h = a * a * (3. - 2. * a);
                        v[i * 3 + 1] * (1. - h)
                            + v[j * 3 + 1] * h
                            + dt * a * (1. - a) * ((1. - a) * v[i * 3 + 2] - a * v[j * 3])
                    }
                    _ if *axis == 1 => glam::Vec4::from_array(
                        Quat::from_array(v[i].to_array())
                            .normalize()
                            .slerp(Quat::from_array(v[j].to_array()).normalize(), a)
                            .to_array(),
                    ),
                    _ => v[i].lerp(v[j], a),
                };
                match axis {
                    0 => pos = value.truncate(),
                    1 => rot = Quat::from_array(value.to_array()).normalize(),
                    _ => scale = value.truncate(),
                }
            }
            let (sc, q, x) =
                convert(parent * Mat4::from_scale_rotation_translation(scale, rot, pos))
                    .to_scale_rotation_translation();
            if !sc.is_finite() || !q.is_finite() || !x.is_finite() {
                return Err("Invalid animation transform".into());
            }
            let back = o.quat().inverse();
            o.keys.push(Key {
                f,
                pos: back * (x - o.pos),
                rot: (back * q).normalize(),
                scale: sc / o.scale,
                ease: Ease::Linear,
                ..Default::default()
            });
        }
        Ok(())
    }
}
