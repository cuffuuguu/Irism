use super::*;

fn line_art(scan: bool) -> App {
    let mut pix = vec![if scan { 255 } else { 0 }; 128 * 96 * 4];
    for y in 0..96 {
        let j = (y * 128 + 64) * 4;
        pix[j..j + 4].copy_from_slice(&[0, 0, 0, 255]);
    }
    let e = Engine::from_rgba(128, 96, &pix).unwrap();
    let scratch = std::env::temp_dir().join(format!("irism-ink-{}", e.doc().id()));
    let mut app = App::init_with_language(scratch, e, Lang::Zh);
    app.home.active = false;
    app.work.prefs.painter = true;
    app.work.prefs.assists = true;
    app.w = 1480;
    app.h = 830;
    app
}

fn action(a: &mut App, cmd: &str) {
    assert!(a.work.action(cmd, "").unwrap(), "{cmd}");
}
