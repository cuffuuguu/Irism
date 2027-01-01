//! Pose editor for the selected actor. Convert UI units here and keep all
//! rig, IK, attachment and lock validation in the shared scene implementation.
use super::Draft;
use crate::reference::{
    BodyBase, Bottom, FaceShape, Figure, Garment, GarmentKind, Gesture3, HandSign, Joint,
    ModelStyle, Pose, ReachGrip, SceneEdit, Vec3,
};

const LIMBS: [(Joint, Joint); 4] = [
    (Joint::WristR, Joint::HandR),
    (Joint::WristL, Joint::HandL),
    (Joint::AnkleR, Joint::ToeR),
    (Joint::AnkleL, Joint::ToeL),
];

const TOPS: [GarmentKind; 6] = [
    GarmentKind::Off,
    GarmentKind::ShortSleeve,
    GarmentKind::LongSleeve,
    GarmentKind::ShortDress,
    GarmentKind::LongDress,
    GarmentKind::Cape,
];
const BOTTOMS: [(Bottom, bool); 5] = [
    (Bottom::Off, false),
    (Bottom::Skirt, false),
    (Bottom::Skirt, true),
    (Bottom::Trousers, false),
    (Bottom::Trousers, true),
];

fn signed(v: f32) -> u32 {
    v.round() as i32 as u32
}

fn sign(f: &Figure) -> u32 {
    u32::from(f.peace[0].is_some()) | (u32::from(f.peace[1].is_some()) << 1)
}

fn outfit_value(g: Garment, field: u32) -> u32 {
    let (upper, lower, cape) = g.pieces();
    match field {
        820 => {
            let top = if cape { GarmentKind::Cape } else { upper };
            TOPS.iter().position(|&t| t == top).unwrap_or(0) as u32
        }
        821 => BOTTOMS
            .iter()
            .position(|&p| p == (lower, g.short_bottom()))
            .unwrap_or(0) as u32,
        822 => signed(g.looseness * 100.),
        823 => signed(g.length * 100.),
        824 => signed(g.stiffness * 100.),
        825 => signed(g.thickness * 100.),
        826 => signed(g.wind * 100.),
        827 => u32::from(g.pleats),
        830..=840 => signed(g.cut[(field - 830) as usize] * 100.),
        _ => 0,
    }
}

fn outfit(mut g: Garment, op: u32, arg: i32) -> Option<Garment> {
    let percent = arg as f32 / 100.;
    let (upper, lower, _) = g.pieces();
    match op {
        820 => {
            let top = *TOPS.get(arg as usize)?;
            g = g.with_clothes(top, lower, g.short_bottom());
        }
        821 => {
            let (bottom, short) = *BOTTOMS.get(arg as usize)?;
            // Replacing the bottom preserves a shirt. A one-piece garment
            // can only be displaced by an explicit new lower silhouette.
            if bottom == Bottom::Off && lower == Bottom::Off {
                return None;
            }
            let top = match upper {
                GarmentKind::ShortSleeve | GarmentKind::LongSleeve => upper,
                _ => GarmentKind::Off,
            };
            g = g.with_clothes(top, bottom, short);
        }
        822..=825 if (0..=100).contains(&arg) => match op {
            822 => g.looseness = percent,
            823 => g.length = percent,
            824 => g.stiffness = percent,
            _ => g.thickness = percent,
        },
        826 if (-100..=100).contains(&arg) => g.wind = percent,
        827 => {
            let count = u8::try_from(arg).ok()?;
            if !Garment::valid_pleats(count) {
                return None;
            }
            g.pleats = count;
        }
        828 => g = Garment::default(),
        830..=840 if (-100..=100).contains(&arg) => g.cut[(op - 830) as usize] = percent,
        _ => return None,
    }
    Some(g)
}

fn limb_value(f: &Figure, field: u32) -> u32 {
    let part = ((field - 760) / 6) as usize;
    let axis = (field - 760) % 6;
    let (base, tip) = LIMBS[part];
    let start = f.joint(base);
    let direction = f.joint(tip) - start;
    // Readouts are local coordinates and bearings. Rotational edits use
    // incremental anatomical axes, so the last input isn't an absolute angle.
    signed(match axis {
        0..=2 => start[axis as usize] * 1000.,
        3 => direction
            .y
            .atan2(direction.x.hypot(direction.z))
            .to_degrees(),
        4 => direction.x.atan2(direction.z).to_degrees(),
        _ => f.limb_roll[part],
    })
}

pub(super) fn info(d: &Draft, field: u32) -> u32 {
    match field {
        754 => return u32::from(d.scene.locks.pose),
        755 => return u32::from(d.scene.locks.objects),
        _ => {}
    }
    let Some(f) = d.scene.figures.get(d.actor) else {
        return 0;
    };
    let j = Joint::ALL.get(d.joint);
    match field {
        730 => d.joint as u32,
        731..=733 => j.map_or(0, |&j| signed(1000. * f.joint(j)[(field - 731) as usize])),
        734 => f.pose as u32,
        735 => f.gesture as u32,
        736 => u32::from(f.base == BodyBase::Female),
        737 => u32::from(f.style == ModelStyle::Anime),
        738 => u32::from(f.simple_face),
        739 => signed(f.gaze),
        740 => signed(100. * f.shape().heads),
        741 => signed(100. * f.shape().shoulders),
        742 => signed(100. * f.shape().hips),
        743 => signed(100. * f.shape().legs),
        744 => signed(100. * f.build),
        745 => signed(100. * f.bust),
        746 => signed(100. * f.scale),
        747 => signed(f.yaw),
        748 => sign(f),
        749 => match f.reach {
            None => 0,
            Some(grip) if grip.paired => 3,
            Some(grip) => 1 + u32::from(grip.left),
        },
        750 => f
            .limb_locks
            .iter()
            .enumerate()
            .fold(0, |bits, (i, locked)| bits | (u32::from(*locked) << i)),
        753 => u32::from(d.scene.locks.pose || j.is_none_or(|&joint| f.joint_locked(joint))),
        760..=783 => limb_value(f, field),
        800..=815 => signed(100. * f.face[(field - 800) as usize]),
        820..=840 => outfit_value(f.garment, field),
        _ => 0,
    }
}

fn change(d: &Draft, op: u32, arg: i32) -> Option<SceneEdit> {
    if crate::workbench::pose::limits(op).is_some_and(|(lo, hi)| !(lo..=hi).contains(&arg)) {
        return None;
    }
    let i = d.actor;
    let f = d.scene.figures.get(i)?;
    let n = arg as usize;
    let value = arg as f32;
    let percent = value / 100.;
    Some(match op {
        731..=733 if (-5000..=5000).contains(&arg) => {
            let joint = *Joint::ALL.get(d.joint)?;
            let mut target = f.joint(joint);
            target[(op - 731) as usize] += value / 1000.;
            SceneEdit::Joint(i, joint, target)
        }
        734 => SceneEdit::Pose(i, *Pose::ALL.get(n)?),
        735 => SceneEdit::Arms(i, *Gesture3::ALL.get(n)?),
        736 => SceneEdit::Body(i, BodyBase::ALL.get(n)?.shape()),
        737 => SceneEdit::Style(i, *ModelStyle::ALL.get(n)?),
        738 if n <= 1 => SceneEdit::SimpleFace(i, n == 1),
        739 => SceneEdit::Gaze(i, value),
        740..=743 => {
            let mut shape = f.shape();
            match op {
                740 => shape.heads = percent,
                741 => shape.shoulders = percent,
                742 => shape.hips = percent,
                _ => shape.legs = percent,
            }
            SceneEdit::Body(i, shape)
        }
        744 => SceneEdit::Build(i, percent),
        745 => SceneEdit::Bust(i, percent),
        746 => SceneEdit::Figure(i, f.position, f.yaw, percent),
        747 => SceneEdit::Figure(i, f.position, value, f.scale),
        // The renderer derives the fingers from the grip, arm gesture and
        // saved palm normals, rather than storing separate phalange joints.
        748 if n <= 3 && sign(f) != n as u32 => SceneEdit::Sign(
            i,
            HandSign {
                hands: [n & 1 != 0, n & 2 != 0],
                forward: true,
                energetic: false,
            },
        ),
        749 if n == 0 => SceneEdit::Arms(i, Gesture3::Relax),
        749 if n <= 3 => SceneEdit::Reach(
            i,
            ReachGrip {
                left: n == 2,
                paired: n == 3,
            },
        ),
        750 | 751 if n < LIMBS.len() => {
            let mut locks = f.limb_locks;
            if op == 750 {
                locks[n] = !locks[n];
            } else {
                locks.fill(true);
                locks[n] = false;
            }
            SceneEdit::LimbLocks(i, locks)
        }
        752 => SceneEdit::LimbLocks(i, [false; 4]),
        760..=783 => {
            let part = ((op - 760) / 6) as usize;
            let axis = ((op - 760) % 6) as usize;
            let mut delta = Vec3::ZERO;
            let mut angles = Vec3::ZERO;
            if axis < 3 {
                delta[axis] = value / 1000.;
            } else {
                angles[axis - 3] = value;
            }
            SceneEdit::AdjustLimb(i, part, delta, angles)
        }
        800..=815 => {
            let mut shape = f.face;
            shape[(op - 800) as usize] = percent;
            SceneEdit::Face(i, shape)
        }
        816 => SceneEdit::Face(i, FaceShape::default()),
        820..=840 => SceneEdit::Garment(i, outfit(f.garment, op, arg)?),
        _ => return None,
    })
}

pub(super) fn action(d: &mut Draft, op: u32, arg: i32, _text: &str) -> bool {
    if op == 730 {
        if d.actor >= d.scene.figures.len() || arg as usize >= Joint::ALL.len() {
            return false;
        }
        d.joint = arg as usize;
        return true;
    }
    if matches!(op, 754 | 755) && (0..=1).contains(&arg) {
        let mut locks = d.scene.locks;
        if op == 754 {
            locks.pose = arg == 1;
        } else {
            locks.objects = arg == 1;
        }
        return d.scene.apply(SceneEdit::Locks(locks));
    }
    let Some(edit) = change(d, op, arg) else {
        return false;
    };
    d.scene.apply(edit)
}
