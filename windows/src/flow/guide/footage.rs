//! Opt-in, offline screenshots. Only the two explicitly supplied project
//! copies are read. The editor never gets an origin path or a save target.
use super::*;
use std::fmt::Write as _;

const WIDTH: i32 = 1920;
const HEIGHT: i32 = 1080;

struct Stage {
    a: App,
    output: PathBuf,
    notes: String,
}
impl Drop for Stage {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.a.hwnd);
        }
        self.a.hwnd = null_mut();
    }
}
impl Stage {
    unsafe fn open(path: &Path, output: &Path, title: &str) -> Self {
        let e = Engine::open(path).unwrap_or_else(|_| panic!("failed to open promo copy"));
        let mut a = App::init(std::env::temp_dir().join(format!(
            "irism-private-footage-{}-{}",
            std::process::id(),
            e.doc().id()
        )));
        a.work = Studio::new(e);
        a.work.prefs.lang = Lang::Zh;
        a.work.prefs.painter = true;
        a.title = title.to_owned();
        a.origin = None;
        a.manual = Some(a.work.doc().version());
        a.status.clear();
        a.work.status.clear();
        a.hover = None;
        a.pan = (0, 0);
        a.zoom = 0.;
        a.dpi = 96;
        a.w = WIDTH;
        a.h = HEIGHT;
        a.screen = vec![255; a.work.doc().width() * a.work.doc().height() * 4];
        a.hwnd = CreateWindowExW(
            0,
            wide("STATIC").as_ptr(),
            wide("Irism").as_ptr(),
            WS_POPUP,
            0,
            0,
            WIDTH,
            HEIGHT,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null_mut()),
            null_mut(),
        );
        assert!(!a.hwnd.is_null() && IsWindowVisible(a.hwnd) == 0);
        Self {
            a,
            output: output.into(),
            notes: String::new(),
        }
    }
    unsafe fn shoot(&mut self, name: &str, operation: &str) {
        let a = &mut self.a;
        a.show_active();
        let version = a.work.doc().version();
        let area = a.view_area();
        let zoom = a.scale() * 100.;
        let (x, y) = a.center();
        let [cx, cy] = a.projection().unproject(x as f32, y as f32);
        writeln!(
            self.notes,
            "{name}.png\t{operation}\t{zoom:.1}%\t{cx:.0},{cy:.0}\t{},{},{},{}",
            area.left, area.top, area.right, area.bottom
        )
        .unwrap();
        preview::export_dib(
            &self.output.join(format!("{name}.png")),
            WIDTH,
            HEIGHT,
            |dc| {
                a.tip.frame = pointer_preview::Frame::allocate(dc, WIDTH, HEIGHT);
                InvalidateRect(a.hwnd, null_mut(), 0);
                paint::draw(a, a.hwnd);
                let frame = a.tip.frame.take().unwrap();
                assert_eq!((frame.w, frame.h), (WIDTH, HEIGHT));
                assert_ne!(BitBlt(dc, 0, 0, WIDTH, HEIGHT, frame.dc, 0, 0, SRCCOPY), 0);
            },
        );
        assert_eq!(a.work.doc().version(), version);
    }
    fn shortcut(&mut self, chord: &str) {
        let command = self.a.work.prefs.shortcut(chord).expect("default shortcut");
        self.a.work.action(&command, "").unwrap();
    }
    fn focus(&mut self, scale: f32, x: f32, y: f32) {
        let a = &mut self.a;
        a.zoom = a.projection().fit * scale;
        let p = [
            x * a.work.doc().width() as f32,
            y * a.work.doc().height() as f32,
        ];
        a.place_at(p, a.center());
    }
}

unsafe fn clip(path: &Path, output: &Path) -> String {
    let mut s = Stage::open(path, output, "原稿.clip");
    let layers = s.a.work.doc().layer_count();
    let original = s.a.work.doc().active();
    s.shoot("clip-01-open", "開啟 CLIP 副本，適合視窗");
    let d = s.a.work.doc();
    let candidate = (0..layers).rev().find(|&i| {
        i != original && d.visible(i) && d.info(i).is_some_and(|l| l.kind == Kind::Paint)
    });
    if let Some(i) = candidate {
        assert!(s.a.work.choose_layer(i));
        s.shoot("clip-02-layer", "切換原稿圖層，檢視圖層面板反白");
    }
    let d = s.a.work.doc();
    let top = (0..layers)
        .rev()
        .find(|&i| d.info(i).is_some_and(|l| l.parent.is_none()))
        .unwrap_or(original);
    assert!(s.a.work.choose_layer(top));
    assert!(s.a.work.e.add_layer("試筆"));
    if candidate.is_none() {
        s.shoot("clip-02-layer", "在原稿上方建立獨立試筆層");
    }
    s.shortcut("N");
    assert_eq!(s.a.work.tool, Tool::Pencil);
    s.shoot("clip-03-pencil", "N 鉛筆，獨立試筆層");
    let key = if s.a.work.prefs.ps { "B" } else { "P" };
    s.shortcut(key);
    assert_eq!(s.a.work.tool, Tool::Ink);
    s.a.work.color([196, 63, 76]);
    let width = s.a.work.doc().width() as f32;
    let height = s.a.work.doc().height() as f32;
    s.a.work.brush.diameter = (width.min(height) * 0.012).clamp(4., 95.);
    s.shoot("clip-04-ink", &format!("{key} 墨筆，選擇朱紅色"));
    let brush = s.a.work.brush.clone();
    let point = |i: u32| {
        let t = i as f32 / 100.;
        let x = width * (0.082 + 0.265 * t);
        let y = height * (0.167 - 0.067 * t + 0.022 * (t * 7.6).sin());
        Sample::new(x, y, 0.18 + 0.82 * (std::f32::consts::PI * t).sin())
    };
    assert!(s.a.work.e.begin(brush, point(0)));
    for i in 1..=100 {
        s.a.work.e.push(point(i));
    }
    assert!(s.a.work.e.end());
    s.shoot("clip-05-stroke", "在試筆層畫一筆有壓力變化的弧線");
    s.shortcut("CTRL+Z");
    assert!(s.a.work.e.can_redo());
    s.shoot("clip-06-undo", "Ctrl+Z 復原筆畫，保留原稿");
    assert!(s.a.work.e.undo());
    assert_eq!(s.a.work.doc().layer_count(), layers);
    s.notes.clone()
}

unsafe fn png(path: &Path, output: &Path) -> String {
    let mut s = Stage::open(path, output, "月夜插畫.png");
    let version = s.a.work.doc().version();
    s.shoot("png-01-fit", "開啟 PNG 副本，全圖適合視窗");
    s.focus(2.0, 0.48, 0.374);
    s.shoot("png-02-zoom", "放大到半身，保留提燈和窗光");
    s.focus(3.65, 0.48, 0.261);
    s.shoot("png-03-face", "以雙眼為中心，檢視臉部細節");
    s.shortcut("I");
    assert_eq!(s.a.work.tool, Tool::Pick);
    let point = [
        s.a.work.doc().width() as f32 * 0.415,
        s.a.work.doc().height() as f32 * 0.267,
    ];
    s.a.work.pick(point[0] as usize, point[1] as usize);
    let (x, y) = s.a.project(point);
    let [r, g, b] = s.a.work.brush.rgb;
    s.shoot(
        "png-04-pick",
        &format!("I 滴管，眼睛取色 #{r:02X}{g:02X}{b:02X}，畫面座標 {x},{y}"),
    );
    s.a.work.preview_mode(Preview::Greyscale).unwrap();
    s.shoot("png-05-value", "灰階預覽，檢查臉部與髮絲明暗");
    s.a.work.preview_mode(Preview::Normal).unwrap();
    s.shoot("png-06-color", "關閉灰階預覽，恢復原色");
    assert_eq!(s.a.work.doc().version(), version);
    s.notes.clone()
}

#[test]
fn promo_private_workspaces() {
    let Some(folder) = std::env::var_os("IRISM_PROMO")
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
    else {
        return;
    };
    let c = PathBuf::from(std::env::var_os("IRISM_PROMO_CLIP").expect("CLIP copy required"));
    let p = PathBuf::from(std::env::var_os("IRISM_PROMO_PNG").expect("PNG copy required"));
    std::fs::create_dir_all(&folder).unwrap();
    let mut notes = String::from("影格\t操作\t縮放\t原圖中心\t畫布範圍\n");
    unsafe {
        notes.push_str(&clip(&c, &folder));
        notes.push_str(&png(&p, &folder));
    }
    std::fs::write(folder.join("footage.tsv"), notes).unwrap();
}
