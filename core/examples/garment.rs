//! Contact sheet of synthetic rigs. cargo run -p irism-core --example garment -- garment.png
use image::RgbaImage;
use irism_core::reference::*;

fn main() {
    use GarmentKind::*;
    use Gesture3::*;
    use Pose::*;
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "garment.png".into());
    let (w, h) = (334, 420);
    let mut sheet = RgbaImage::new(w * 4, h * 2);
    let cases = [
        (Stand, Relax, ShortSleeve, 12., 0., 1.57, vec3(0., 1.27, 0.)),
        (Stand, Cup, LongSleeve, 37., 0., 1.43, vec3(0., 1.27, 0.13)),
        (Lean, Cup, LongSleeve, 62., 0., 1.58, vec3(0., 1.1, 0.2)),
        (
            Stretch,
            Relax,
            ShortSleeve,
            15.,
            0.,
            2.13,
            vec3(-0.18, 1.27, 0.),
        ),
        (Stand, Hips, Skirt, 12., 0.54, 1.88, vec3(0., 0.84, 0.)),
        (Sit, Cup, LongDress, 31., 0., 2.31, vec3(0., 0.69, 0.16)),
        (Sit, Read, ShortDress, 79., 0., 2.25, vec3(0., 0.68, 0.16)),
        (Walk, Relax, Cape, 149., 0.95, 2.9, vec3(0.1, 0.91, 0.)),
    ];
    for (i, (pose, gesture, kind, yaw, wind, distance, focus)) in cases.into_iter().enumerate() {
        let mut f = Figure::new(pose, gesture);
        f.garment = Garment {
            kind,
            wind,
            looseness: 0.63,
            ..Garment::default()
        };
        let mut scene = Scene {
            figures: vec![f],
            grid: false,
            ..Scene::default()
        };
        if pose == Sit {
            scene
                .props
                .push(Prop::new(PropKind::Chair, vec3(0., 0., 0.078)));
        }
        if let Some(p) = Prop::handheld(&scene.figures[0]) {
            scene.props.push(p);
        }
        let cam = Camera {
            yaw,
            distance,
            focus,
            ..scene.camera
        };
        let bytes = scene.render(cam, w as usize, h as usize, Quality::Fine);
        image::imageops::replace(
            &mut sheet,
            &RgbaImage::from_raw(w, h, bytes).unwrap(),
            (i % 4) as i64 * w as i64,
            (i / 4) as i64 * h as i64,
        );
    }
    sheet.save(path).unwrap();
}
