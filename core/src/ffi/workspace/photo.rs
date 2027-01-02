//! Convert reviewed image-space points to a reference rig. This is planar
//! retargeting, not a depth estimate. No photo is stored in IRSP.
use super::Session;
use crate::reference::{self, Camera, Figure, Gesture3, Joint, Pose, Scene, Vec3};
#[cfg(any(target_os = "android", target_os = "linux", test))]
mod detector;

#[cfg(any(target_os = "android", target_os = "linux", test))]
pub(super) fn detect(
    dir: &std::path::Path,
    rgba: &[u8],
    w: usize,
    h: usize,
) -> Option<[[f32; 2]; 20]> {
    if !(32..=1440).contains(&w) || !(32..=1440).contains(&h) || rgba.len() != w * h * 4 {
        return None;
    }
    let points = detector::detect(dir, rgba, w, h)?;
    points
        .iter()
        .flatten()
        .all(|x| (0.0..=1.).contains(x))
        .then_some(points)
}
const PARENTS: [usize; 19] = [
    0, 1, 2, 1, 4, 5, 6, 1, 8, 9, 10, 0, 12, 13, 14, 0, 16, 17, 18,
];

fn scene(points: &[f32], width: u32, height: u32, aspect: f32) -> Option<Scene> {
    if points.len() != 40
        || !(32..=8192).contains(&width)
        || !(32..=8192).contains(&height)
        || width * height > 16_000_000
        || !points.iter().all(|p| (0.0..=1.).contains(p))
        || !aspect.is_finite()
        || aspect <= 0.
    {
        return None;
    }
    let at = |j: usize| {
        Vec3::new(
            points[j * 2] * width as f32,
            -points[j * 2 + 1] * height as f32,
            0.,
        )
    };
    let rig = Figure::new(Pose::Stand, Gesture3::Relax);
    let mut target = rig.clone();
    // Preserve anatomical lengths and neutral depth, deriving only the
    // screen-space directions of the 19 bones from the annotation.
    for (child, &parent) in PARENTS.iter().enumerate() {
        let i = child + 1;
        let direction = at(i) - at(parent);
        if direction.length_squared() < 0.25 {
            return None;
        }
        let (a, b) = (Joint::ALL[parent], Joint::ALL[i]);
        let old = rig.joint(b) - rig.joint(a);
        target[b] = target.joint(a) + direction.normalize() * old.x.hypot(old.y) + Vec3::Z * old.z;
    }
    let mut low = Vec3::splat(f32::INFINITY);
    let mut high = Vec3::splat(f32::NEG_INFINITY);
    for j in Joint::ALL {
        low = low.min(target.joint(j));
        high = high.max(target.joint(j));
    }
    let lift = Vec3::Y * (0.055 - low.y);
    let joints = Joint::ALL.map(|j| (target.joint(j) + lift).to_array());
    let mut actor = reference::predicted_figure(&joints)?;
    actor.pose = reference::closest_body(&actor);
    let span = high - low;
    let fov = 32_f32;
    let h = (span.y + 0.36).max((span.x + 0.35) / aspect);
    let distance = (h * 0.53 * (aspect * 1.4).min(1.) / (fov.to_radians() * 0.5).tan()
        + span.z * 0.5)
        .clamp(0.55, 45.);
    let scene = Scene {
        figures: vec![actor],
        figures_only: true,
        grid: false,
        camera: Camera {
            yaw: 0.,
            pitch: 0.,
            roll: 0.,
            fov,
            distance,
            focus: (low + high) * 0.5 + lift,
        },
        ..Scene::default()
    };
    scene.valid().then_some(scene)
}

pub(super) fn set(s: &mut Session, points: &[f32], width: u32, height: u32) -> bool {
    let d = s.engine.doc();
    if s.workspace.busy()
        || s.engine.is_drawing()
        || s.engine.quick_mask()
        || super::editing_figure(s)
        || s.contact.active().is_some()
        || d.total_tiles().saturating_add(d.span()) > s.engine.allocation_limit()
    {
        return false;
    }
    let Some(scene) = scene(points, width, height, d.width() as f32 / d.height() as f32) else {
        return false;
    };
    s.engine.add_scene("3D", scene, 220).is_some()
}

/// Android's default codec cannot read TIFF. Decode and apply orientation
/// before showing the bitmap, with a lower budget than the desktop importer.
pub(super) fn decode(path: &std::path::Path, out: &mut [u8]) -> u32 {
    fn checked(path: &std::path::Path) -> Option<(Vec<u8>, [usize; 2])> {
        use image::{ImageDecoder, ImageFormat, ImageReader, Limits};
        let meta = path.metadata().ok()?;
        if !meta.is_file() || meta.len() > 32 * 1024 * 1024 {
            return None;
        }
        let mut reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
        if !matches!(
            reader.format(),
            Some(ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Tiff)
        ) {
            return None;
        }
        let mut limits = Limits::default();
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(8192);
        limits.max_alloc = Some(96 * 1024 * 1024);
        reader.limits(limits);
        let mut decoder = reader.into_decoder().ok()?;
        let (w, h) = decoder.dimensions();
        if w.min(h) < 32
            || w.max(h) > 8192
            || w * h > 16_000_000
            || decoder.total_bytes() > 64 * 1024 * 1024
        {
            return None;
        }
        let orientation = decoder.orientation().ok()?;
        let mut image = image::DynamicImage::from_decoder(decoder).ok()?;
        image.apply_orientation(orientation);
        if w.max(h) > 1440 {
            image = image.resize(1440, 1440, image::imageops::FilterType::Triangle);
        }
        let size = [image.width() as usize, image.height() as usize];
        if size[0].min(size[1]) < 32 {
            return None;
        }
        Some((image.into_rgba8().into_raw(), size))
    }
    let Some((pixels, [w, h])) = checked(path) else {
        return 0;
    };
    if pixels.len() > out.len() {
        return 0;
    }
    for (src, dst) in pixels.chunks_exact(4).zip(out.chunks_exact_mut(4)) {
        for c in 0..3 {
            dst[c] = crate::mix(239, src[c], src[3])
        }
        dst[3] = 255;
    }
    ((w as u32) << 16) | h as u32
}
