use super::*;

const SIZE: [f32; 2] = [480., 360.];
const CENTER: [f32; 2] = [240., 180.];

fn setup() -> Studio {
    let mut s = Studio::new(Engine::new(480, 360, 1).unwrap());
    s.choose(Tool::Ink);
    s.action("view.perspective.one", "").unwrap();
    s
}

fn contact(s: &mut Studio, start: [f32; 2], end: [f32; 2]) -> [f32; 2] {
    assert!(s.begin(Sample::new(start[0], start[1], 0.2), false, None));
    s.update(Sample::new(end[0], end[1], 0.7));
    let snapped = s.perspective_contact().unwrap();
    s.cancel();
    snapped
}
