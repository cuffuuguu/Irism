//! Local, geometry-only import for the detached figure inspector.
//! The same parser as the desktop editor discards paths and material links.
//! Selection and edits live in the draft until its single Apply transaction.
use super::Draft;
use crate::reference::{MAX_ASSET_BYTES, MeshAsset, PropKind, SceneEdit};
use std::{fs::File, io::Read, path::Path, sync::Arc};

fn read(path: &Path) -> Option<Arc<MeshAsset>> {
    let ext = path.extension()?.to_str()?;
    let binary = ext.eq_ignore_ascii_case("glb");
    if !path.is_absolute()
        || (!binary && !ext.eq_ignore_ascii_case("obj"))
        || !path.symlink_metadata().ok()?.file_type().is_file()
    {
        return None;
    }
    let mut file = File::open(path).ok()?;
    let metadata = file.metadata().ok()?;
    let size = usize::try_from(metadata.len()).ok()?;
    if !metadata.is_file() || !(1..=MAX_ASSET_BYTES).contains(&size) {
        return None;
    }
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(size).ok()?;
    bytes.resize(size, 0);
    file.read_exact(&mut bytes).ok()?;
    if file.read(&mut [0]).ok()? != 0 || bytes.starts_with(b"glTF") != binary {
        return None;
    }
    MeshAsset::parse(&bytes).ok().map(Arc::new)
}

pub(super) fn action(d: &mut Draft, op: u32, arg: i32, text: &str) -> bool {
    let s = &mut d.scene;
    let i = d.prop;
    if op == 851 && (arg as usize) < s.props.len() {
        d.prop = arg as usize;
        return true;
    }
    if s.locks.objects {
        return false;
    }
    if op == 850 && matches!(arg, 0 | 1) {
        if (arg == 1 && i >= s.props.len()) || (arg == 0 && s.props.len() >= 48) {
            return false;
        }
        let Some(asset) = read(Path::new(text)) else {
            return false;
        };
        if arg == 0 {
            if !s.apply(SceneEdit::AddProp(PropKind::Box)) {
                return false;
            }
            d.prop = s.props.len() - 1;
        }
        s.figures_only = false;
        return s.replace_asset(d.prop, asset);
    }
    if op == 853 {
        let Some(&kind) = PropKind::ALL.get(arg as usize) else {
            return false;
        };
        if !s.apply(SceneEdit::AddProp(kind)) {
            return false;
        }
        d.prop = s.props.len() - 1;
        return true;
    }
    let Some(p) = s.props.get(i) else {
        return false;
    };
    let edit = match (op, arg) {
        (854, 0) => SceneEdit::RemoveProp(i),
        (855, 0) => SceneEdit::RemoveAsset(i),
        (860..=862, -4000..=4000) => {
            let mut position = p.position;
            position[(op - 860) as usize] = arg as f32 / 100.;
            SceneEdit::Prop(i, position, p.scale, p.yaw)
        }
        (863, -180..=180) => SceneEdit::Prop(i, p.position, p.scale, arg as f32),
        (864, -180..=180) => SceneEdit::PropAngles(i, arg as f32, p.roll),
        (865, -180..=180) => SceneEdit::PropAngles(i, p.pitch, arg as f32),
        (866..=868, 2..=1600) => {
            let mut scale = p.scale;
            scale[(op - 866) as usize] = arg as f32 / 100.;
            SceneEdit::Prop(i, p.position, scale, p.yaw)
        }
        (869, 2..=1600) => {
            let scale = p.scale / p.scale.max_element() * (arg as f32 / 100.);
            SceneEdit::Prop(i, p.position, scale, p.yaw)
        }
        (872..=874, 0..=255) => {
            let mut tint = p.tint;
            tint[(op - 872) as usize] = arg as u8;
            SceneEdit::Tint(i, tint)
        }
        _ => return false,
    };
    s.apply(edit)
}

pub(super) fn info(d: &Draft, field: u32) -> u32 {
    let props = &d.scene.props;
    match field {
        851 => return d.prop as u32,
        852 => return props.len() as u32,
        853 => return u32::MAX,
        _ => (),
    }
    let Some(p) = props.get(d.prop) else {
        return 0;
    };
    let signed = |v: f32| v.round() as i32 as u32;
    let angle = |v: f32| {
        signed(if v.abs() > 180. {
            (v + 180.).rem_euclid(360.) - 180.
        } else {
            v
        })
    };
    match field {
        856 => PropKind::ALL
            .iter()
            .position(|&kind| kind == p.kind)
            .unwrap_or(0) as u32,
        857 => u32::from(p.asset.is_some()),
        858 => p
            .asset
            .as_ref()
            .map_or(0, |mesh| mesh.triangle_count() as u32),
        860..=862 => signed(p.position[(field - 860) as usize] * 100.),
        863 => angle(p.yaw),
        864 => angle(p.pitch),
        865 => angle(p.roll),
        866..=868 => signed(p.scale[(field - 866) as usize] * 100.),
        869 => signed(p.scale.max_element() * 100.),
        872..=874 => p.tint[(field - 872) as usize] as u32,
        _ => 0,
    }
}
