use super::*;

fn panel() -> Panel {
    let work = Studio::new(Engine::new(48, 48, 1).unwrap());
    Panel::new(&work, false, true).unwrap()
}
fn center(c: Control) -> Sample {
    let r = c.area();
    Sample::new(
        ((r.left + r.right) / 2) as f32,
        ((r.top + r.bottom) / 2) as f32,
        0.4,
    )
}

#[test]
fn controls_have_distinct_hit_areas_and_localized_labels() {
    for c in controls() {
        let r = c.area();
        assert!(r.left >= 0 && r.top >= 0 && r.right <= WIDTH && r.bottom <= HEIGHT);
        for (x, y) in [(r.left, r.top), (r.right - 1, r.bottom - 1)] {
            assert_eq!(locate(x, y), Some(c));
            assert_eq!(controls().filter(|k| hit(k.area(), x, y)).count(), 1);
        }
        for l in [Lang::Zh, Lang::Ja, Lang::En] {
            assert!(!c.label(l).is_empty());
        }
    }
    assert_eq!(locate(0, 0), None);
    assert_eq!(value(Knob::Diameter, 0.25), "0.25");
    assert_eq!(value(Knob::Curve, 1.), "1.00");
}
#[test]
fn keyboard_order_and_button_release_follow_enabled_state() {
    let mut p = panel();
    assert!(!p.enabled(Undo));
    let order: Vec<_> = controls().filter(|c| *c != Pad && p.enabled(*c)).collect();
    for &c in &order {
        p.cycle(false);
        assert_eq!(p.focus, Some(c));
    }
    p.cycle(false);
    assert_eq!(p.focus, order.first().copied());
    p.cycle(true);
    assert_eq!(p.focus, order.last().copied());
    for c in [Save, Cancel, Apply, Value(Knob::Curve)] {
        let pt = center(c);
        p.begin(Device::Mouse, pt, false);
        assert_eq!(p.end(Device::Mouse, 0, 0, false), None);
        p.begin(Device::Mouse, pt, false);
        assert_eq!(p.end(Device::Mouse, pt.x as i32, pt.y as i32, true), None);
        p.begin(Device::Mouse, pt, false);
        assert_eq!(
            p.end(Device::Mouse, pt.x as i32, pt.y as i32, false),
            Some(c)
        );
    }
}
#[test]
fn pressure_curve_slider_and_reset_are_private_until_apply() {
    let mut work = Studio::new(Engine::new(48, 48, 1).unwrap());
    let mut p = Panel::new(&work, false, false).unwrap();
    let old = work.brush.diameter;
    let original = p.s.dynamics().gamma;
    for c in [Soft, Linear, Firm] {
        p.activate(c);
        assert!(p.selected(c));
    }
    let mut point = center(Graph);
    point.y = (Graph.area().bottom - 26) as f32;
    p.begin(Device::Mouse, point, false);
    p.end(Device::Mouse, 0, 0, false);
    assert!((p.s.dynamics().gamma - 2.).abs() < 0.03);
    let slider = Slider(Knob::Diameter);
    p.begin(Device::Mouse, center(slider), false);
    p.motion(Device::Mouse, Sample::new(0., 0., 1.));
    assert_eq!(p.s.value(Knob::Diameter), 0.25);
    p.motion(Device::Mouse, Sample::new(600., 0., 1.));
    assert_eq!(p.s.value(Knob::Diameter), 2048.);
    p.end(Device::Mouse, 0, 0, false);
    assert_eq!(work.brush.diameter, old);
    p.activate(Reset);
    assert_eq!(p.s.value(Knob::Diameter), old);
    assert_eq!(p.s.dynamics().gamma, original);
    p.activate(Firm);
    p.s.apply(&mut work, None).unwrap();
    assert_eq!(work.dynamics.gamma, 1.8);
}
#[test]
fn pad_owns_one_contact_and_cancel_does_not_add_a_trial() {
    let mut p = panel();
    let pen = Device::Ink(19);
    let point = center(Pad);
    p.begin(pen, point, false);
    assert_eq!(p.drag, Some((Pad, pen)));
    assert_eq!(p.pressure, 0.4);
    for other in [Device::Ink(20), Device::Mouse, Device::WinTab] {
        p.motion(other, Sample::new(500., 110., 0.9));
        p.end(other, 0, 0, false);
        assert_eq!(p.drag, Some((Pad, pen)));
        assert_eq!(p.pressure, 0.4);
    }
    p.motion(pen, Sample::new(650., 150., 0.8));
    assert_eq!(p.pressure, 0.8);
    p.end(pen, 0, 0, false);
    assert_eq!(p.s.trial_count(), 1);
    assert!(p.enabled(Undo));
    p.begin(Device::WinTab, point, true);
    assert_eq!(p.drag, Some((Pad, Device::WinTab)));
    p.end(Device::WinTab, 0, 0, true);
    assert_eq!(p.s.trial_count(), 1);
    p.activate(Undo);
    assert!(!p.enabled(Undo));
    p.activate(Demo);
    assert!(p.s.has_sample());
    p.activate(Clear);
    assert!(!p.enabled(Clear));
    p.adjust(Mouse, -75.);
    let s = p.sample(Device::Mouse, point);
    assert_eq!((s.x, s.y, s.pressure), (192., 88., 0.25));
    assert_eq!(p.sample(pen, point).pressure, 0.4);
}
