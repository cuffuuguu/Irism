//! Columns compare editable male and female proportions in the same lighting.
use image::RgbaImage;
use irism_core::reference::*;

fn main() {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "figures_m3.png".into());
    let (w, h) = (340, 480);
    let mut sheet = RgbaImage::new(w * 2, h * 3);
    for (row, (pose, gesture, kind, yaw, distance, focus)) in [
        (
            Pose::Stand,
            Gesture3::Relax,
            GarmentKind::Off,
            0.,
            2.91,
            vec3(0., 0.895, 0.),
        ),
        (
            Pose::Stand,
            Gesture3::Cup,
            GarmentKind::Off,
            38.,
            1.59,
            vec3(0., 1.28, 0.10),
        ),
        (
            Pose::Sit,
            Gesture3::Read,
            GarmentKind::LongDress,
            46.,
            2.41,
            vec3(0., 0.69, 0.16),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        for (col, shape) in [BodyShape::MALE, BodyShape::FEMALE].into_iter().enumerate() {
            let mut f = Figure::new(pose, gesture);
            f.set_shape(shape);
            f.garment.kind = kind;
            let mut scene = Scene {
                figures: vec![f],
                construction: false,
                grid: false,
                ..Scene::default()
            };
            if pose == Pose::Sit {
                scene
                    .props
                    .push(Prop::new(PropKind::Chair, vec3(0., 0., 0.078)));
            }
            if let Some(prop) = Prop::handheld(&scene.figures[0]) {
                scene.props.push(prop);
            }
            let camera = Camera {
                yaw,
                distance,
                focus,
                ..scene.camera
            };
            let pixels = scene.render(camera, w as usize, h as usize, Quality::Fine);
            image::imageops::replace(
                &mut sheet,
                &RgbaImage::from_raw(w, h, pixels).unwrap(),
                col as i64 * w as i64,
                row as i64 * h as i64,
            );
        }
    }
    sheet.save(path).unwrap();
}
