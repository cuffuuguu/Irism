//! Native thumbnail gallery. The worker owns only temporary preview rigs.
//! No window handles or editor state cross the thread boundary.
use super::*;
use crate::publishing::{Form, Panel};
use irism_core::reference::*;
use std::sync::mpsc::{self, Receiver};
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_SELECTED};
#[cfg(test)]
mod values;

const FIRST: i32 = 38340;
const PREV: i32 = 38349;
const NEXT: i32 = 38350;
const PAGE: i32 = 38351;
const COUNT: usize = 8;
const W: usize = 224;
const H: usize = 210;

fn tr(l: Lang, labels: [&'static str; 5]) -> &'static str {
    labels[match l {
        Lang::Zh => 0,
        Lang::ZhHans => 1,
        Lang::Ja => 2,
        Lang::En => 3,
        Lang::Ko => 4,
    }]
}

struct Choice {
    name: &'static str,
    scene: Scene,
}
fn scenes(l: Lang) -> Vec<Choice> {
    let presets = [
        (
            ["攝影棚", "摄影棚", "スタジオ", "Studio", "스튜디오"],
            "一個人站在攝影棚",
        ),
        (
            ["街角", "街角", "街角", "Street corner", "길모퉁이"],
            "一個人站在街角",
        ),
        (
            [
                "雨夜候車亭",
                "雨夜候车亭",
                "雨のバス停",
                "Rainy bus stop",
                "비 오는 정류장",
            ],
            "雨夜，一個人坐在候車亭的長椅上",
        ),
        (
            [
                "車內前座",
                "车内前座",
                "車の前席",
                "Front seat",
                "자동차 앞좌석",
            ],
            "一個人坐在車子前座，鏡頭從後方拍",
        ),
        (
            [
                "窗邊閱讀",
                "窗边阅读",
                "窓辺で読書",
                "Window seat",
                "창가에서 독서",
            ],
            "一個人坐在窗邊看書",
        ),
        (
            [
                "貼地街景",
                "贴地街景",
                "路面から",
                "Low street view",
                "낮은 거리 시점",
            ],
            "一個人在街上散步，鏡頭很低",
        ),
        (
            [
                "黃昏長椅",
                "黄昏长椅",
                "夕暮れのベンチ",
                "Dusk bench",
                "노을 벤치",
            ],
            "黃昏，一個人坐在長椅上捧杯",
        ),
        (
            ["仰望月光", "仰望月光", "月を見上げる", "Moonlight", "달빛"],
            "夜晚，一個人抬頭看著月亮",
        ),
    ];
    presets
        .into_iter()
        .filter_map(|(labels, prompt)| {
            let name = tr(l, labels);
            let mut scene = compose_scenes(prompt)
                .ok()?
                .into_iter()
                .find(|s| s.figures.len() == 1 && s.valid())?;
            scene.description = name.into();
            Some(Choice { name, scene })
        })
        .collect()
}

fn poses(l: Lang, existing: Option<&Scene>) -> Vec<Choice> {
    let mut base = existing.cloned().unwrap_or_default();
    if base.locks.pose || base.figures.is_empty() {
        return vec![];
    }
    if existing.is_none() {
        base.grid = false;
    }
    crate::reference_window::pose_choices()
        .into_iter()
        .filter_map(|pose| {
            let mut scene = base.clone();
            if !scene.apply(SceneEdit::Pose(0, pose)) && scene.figures[0].pose != pose {
                return None;
            }
            Some(Choice {
                name: pose.name(l),
                scene,
            })
        })
        .collect()
}

fn preview(scene: &Scene, pose: bool) -> Scene {
    if !pose {
        return scene.clone();
    }
    // Isolate the posed rig for comparison, independent of the saved lens.
    let mut f = scene.figures[0].clone();
    f.position = Vec3::ZERO;
    f.yaw = 0.;
    f.scale = 1.;
    let mut lo = f[Joint::Head];
    let mut hi = lo;
    for j in Joint::ALL {
        lo = lo.min(f[j]);
        hi = hi.max(f[j]);
    }
    let span = hi - lo;
    let camera = Camera {
        focus: (lo + hi) * 0.5,
        distance: ((span.y + 0.39).max(span.x + span.z * 0.43 + 0.4) * 1.53 + span.z * 0.22)
            .clamp(1.45, 30.),
        yaw: if f.pose == Pose::Recline { 56. } else { 25. },
        pitch: if f.pose == Pose::Recline { 46. } else { 9. },
        ..Camera::default()
    };
    let props = Vec::new();
    Scene {
        figures: vec![f],
        props,
        camera,
        grid: false,
        ..Scene::default()
    }
}
fn thumbnail(scene: &Scene) -> Option<Vec<u8>> {
    let mut pixels = scene.render(scene.camera, W, H, Quality::Drag);
    if pixels.len() != W * H * 4 {
        return None;
    }
    for p in pixels.chunks_exact_mut(4) {
        p.swap(0, 2);
    }
    Some(pixels)
}

struct Gallery {
    choices: Vec<Choice>,
    page: usize,
    images: Vec<Option<Vec<u8>>>,
    incoming: Receiver<(usize, Option<Vec<u8>>)>,
}
impl Gallery {
    fn index(&self, id: i32) -> Option<usize> {
        let slot = usize::try_from(id - FIRST).ok()?;
        let i = self.page * COUNT + slot;
        (slot < COUNT && i < self.choices.len()).then_some(i)
    }
    unsafe fn update(&self, h: HWND) {
        for id in FIRST..FIRST + COUNT as i32 {
            let ctrl = GetDlgItem(h, id);
            if let Some(i) = self.index(id) {
                SetWindowTextW(ctrl, wide(self.choices[i].name).as_ptr());
                ShowWindow(ctrl, SW_SHOW);
                InvalidateRect(ctrl, null_mut(), 0);
            } else {
                ShowWindow(ctrl, SW_HIDE);
            }
        }
        let pages = self.choices.len().div_ceil(COUNT);
        if pages > 1 {
            publishing::caption(h, PAGE, &format!("{} / {}", self.page + 1, pages));
            publishing::enable(h, PREV, self.page > 0);
            publishing::enable(h, NEXT, self.page + 1 < pages);
        }
        SetFocus(GetDlgItem(h, FIRST));
    }
    unsafe fn draw(&self, item: &DRAWITEMSTRUCT, i: usize) {
        let dc = item.hDC;
        let saved = SaveDC(dc);
        let mut area = item.rcItem;
        let active = item.itemState & (ODS_SELECTED | ODS_FOCUS) != 0;
        let brush = CreateSolidBrush(if active { 0x00d4b16e } else { 0x003d3531 });
        FillRect(dc, &area, brush);
        DeleteObject(brush);
        let inset = (area.right - area.left) / 45 + 1;
        let text_height = (area.bottom - area.top) / 6;
        let mut frame = area;
        frame.left += inset;
        frame.right -= inset;
        frame.top += inset;
        frame.bottom -= text_height;
        if let Some(pixels) = &self.images[i] {
            let scale = ((frame.right - frame.left) as f32 / W as f32)
                .min((frame.bottom - frame.top) as f32 / H as f32);
            let x = (frame.right + frame.left) / 2;
            let y = (frame.top + frame.bottom) / 2;
            let w = (W as f32 * scale * 0.5) as i32;
            let h = (H as f32 * scale * 0.5) as i32;
            paint::dib(
                dc,
                RECT {
                    left: x - w,
                    top: y - h,
                    right: x + w,
                    bottom: y + h,
                },
                W as i32,
                H as i32,
                pixels.as_ptr().cast(),
                true,
            );
        }
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, if active { 0x00282218 } else { 0x00f3f0ed });
        if self.images[i].is_some() {
            area.top = frame.bottom;
        }
        DrawTextW(
            dc,
            wide(self.choices[i].name).as_ptr(),
            -1,
            &mut area,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
        if saved != 0 {
            RestoreDC(dc, saved);
        }
    }
}
impl Panel for Gallery {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, p: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => {
                self.update(h);
                SetTimer(h, 1, 45, None);
                return 0;
            }
            WM_TIMER => loop {
                match self.incoming.try_recv() {
                    Ok((i, image)) => {
                        self.images[i] = image;
                        if i / COUNT == self.page {
                            InvalidateRect(
                                GetDlgItem(h, FIRST + (i % COUNT) as i32),
                                null_mut(),
                                0,
                            );
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        KillTimer(h, 1);
                        break;
                    }
                }
            },
            WM_DRAWITEM if p != 0 => {
                let Some(i) = self.index(w as i32) else {
                    return 0;
                };
                self.draw(&*(p as *const DRAWITEMSTRUCT), i);
            }
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_COMMAND if w >> 16 == 0 => {
                let id = match w as u16 as i32 {
                    IDOK => GetDlgCtrlID(GetFocus()),
                    other => other,
                };
                if id == IDCANCEL {
                    EndDialog(h, 0);
                } else if id == PREV || id == NEXT {
                    let last = self.choices.len().div_ceil(COUNT) - 1;
                    self.page = if id == NEXT {
                        (self.page + 1).min(last)
                    } else {
                        self.page.saturating_sub(1)
                    };
                    self.update(h);
                } else if let Some(i) = self.index(id) {
                    EndDialog(h, i as isize + 1);
                } else {
                    return 0;
                }
            }
            _ => return 0,
        }
        1
    }
}

pub(super) unsafe fn choose(
    owner: HWND,
    l: Lang,
    pose: bool,
    existing: Option<&Scene>,
) -> Option<Scene> {
    if pose && existing.is_some_and(|s| s.locks.pose) {
        msg(
            owner,
            tr(
                l,
                [
                    "請先解除姿勢鎖定。",
                    "请先解除姿势锁定。",
                    "ポーズのロックを解除してください。",
                    "Unlock the pose before choosing another.",
                    "먼저 포즈 잠금을 해제하세요.",
                ],
            ),
            MB_OK | MB_ICONINFORMATION,
        );
        return None;
    }
    let choices = if pose { poses(l, existing) } else { scenes(l) };
    if choices.is_empty() {
        return None;
    }
    let form = gallery_form(l, pose, choices.len() > COUNT);
    run_gallery(owner, pose, choices, form, false)
}

fn gallery_form(l: Lang, pose: bool, paged: bool) -> Form {
    let title = if pose {
        tr(
            l,
            [
                "選擇姿勢",
                "选择姿势",
                "ポーズを選択",
                "Choose a pose",
                "포즈 선택",
            ],
        )
    } else {
        tr(
            l,
            [
                "選擇場景",
                "选择场景",
                "シーンを選択",
                "Choose a scene",
                "장면 선택",
            ],
        )
    };
    cards_form(l, title, paged)
}

fn cards_form(l: Lang, title: &str, paged: bool) -> Form {
    let mut form = Form::new(title, 420, 248);
    for j in 0..COUNT {
        let slot = j as u16;
        form.control(
            0x80,
            FIRST + j as i32,
            WS_TABSTOP | BS_OWNERDRAW as u32,
            [8 + 102 * (slot % 4), 8 + 103 * (slot / 4), 97, 98],
            "",
        );
    }
    if paged {
        form.button(
            PREV,
            [8, 219, 58, 18],
            tr(l, ["上一頁", "上一页", "前へ", "Previous", "이전"]),
        );
        form.label(PAGE, [76, 222, 32, 14], "");
        form.button(
            NEXT,
            [110, 219, 58, 18],
            tr(l, ["下一頁", "下一页", "次へ", "Next", "다음"]),
        );
    }
    form.button(
        IDCANCEL,
        [347, 219, 63, 18],
        l.text("取消", "キャンセル", "Cancel"),
    );
    form
}

unsafe fn run_gallery(
    owner: HWND,
    pose: bool,
    choices: Vec<Choice>,
    form: Form,
    three_values: bool,
) -> Option<Scene> {
    let jobs: Vec<_> = choices
        .iter()
        .map(|item| preview(&item.scene, pose))
        .collect();
    let (send, incoming) = mpsc::channel();
    // A single worker renders in page order. Dropping the dialog receiver
    // stops work after the current card. Text buttons still work on failure.
    let _ = thread::Builder::new()
        .name("irism-scene-picker".into())
        .spawn(move || {
            for (i, scene) in jobs.iter().enumerate() {
                let mut image = thumbnail(scene);
                if three_values && let Some(pixels) = &mut image {
                    // These thumbnails are neutral grayscale before quantization.
                    ValueMode::Three.apply(pixels);
                }
                if send.send((i, image)).is_err() {
                    break;
                }
            }
        });
    let mut gallery = Gallery {
        images: vec![None; choices.len()],
        choices,
        page: 0,
        incoming,
    };
    let result = match form.show(owner, true, &mut gallery) {
        Ok(result) => result,
        Err(error) => {
            msg(owner, &error, MB_OK | MB_ICONERROR);
            return None;
        }
    };
    let i = usize::try_from(result.checked_sub(1)?).ok()?;
    gallery.choices.get(i).map(|choice| choice.scene.clone())
}

#[cfg(test)]
pub(super) unsafe fn gallery_preview(l: Lang, pose: bool, draw: impl FnOnce(HWND)) {
    let choices = if pose { poses(l, None) } else { scenes(l) };
    assert!(choices.len() >= COUNT);
    let images = choices
        .iter()
        .take(COUNT)
        .map(|choice| thumbnail(&preview(&choice.scene, pose)))
        .collect::<Vec<_>>();
    assert!(images.iter().all(Option::is_some));
    let form = gallery_form(l, pose, choices.len() > COUNT);
    let mut gallery = Gallery {
        choices,
        page: 0,
        images,
        incoming: mpsc::channel().1,
    };
    publishing::test_form(form, &mut gallery, true, |h, _| draw(h));
}

#[cfg(test)]
pub(super) unsafe fn paint_gallery_cards(h: HWND, dc: HDC) {
    // Print just the standard footer controls in client coordinates. WM_PRINT
    // on the whole dialog can add the non-client offset to every child and
    // draw the thumbnail labels twice when the cards are rendered below.
    for id in [PREV, PAGE, NEXT, IDCANCEL] {
        let control = GetDlgItem(h, id);
        if control.is_null() {
            continue;
        }
        let mut r = RECT::default();
        GetWindowRect(control, &mut r);
        MapWindowPoints(null_mut(), h, (&raw mut r).cast(), 2);
        let saved = SaveDC(dc);
        IntersectClipRect(dc, r.left, r.top, r.right, r.bottom);
        SetViewportOrgEx(dc, r.left, r.top, null_mut());
        SendMessageW(
            control,
            WM_PRINTCLIENT,
            dc as usize,
            (PRF_CLIENT | PRF_ERASEBKGND) as isize,
        );
        RestoreDC(dc, saved);
    }
    // Owner-drawn buttons are not painted by WM_PRINT on all Windows builds.
    // Use the real template geometry, font and dialog's WM_DRAWITEM handler.
    for slot in 0..COUNT {
        let id = FIRST + slot as i32;
        let button = GetDlgItem(h, id);
        assert!(!button.is_null());
        let mut r = RECT::default();
        GetWindowRect(button, &mut r);
        MapWindowPoints(null_mut(), h, (&raw mut r).cast(), 2);
        let save = SaveDC(dc);
        let font = SendMessageW(button, WM_GETFONT, 0, 0);
        if font != 0 {
            SelectObject(dc, font as HGDIOBJ);
        }
        let item = DRAWITEMSTRUCT {
            CtlID: id as u32,
            hwndItem: button,
            hDC: dc,
            rcItem: r,
            ..Default::default()
        };
        // A dialog's handled return does not set DWLP_MSGRESULT. Check the
        // actual client pixels, independent of what SendMessageW returns.
        paint::fill(dc, r, 0xff00ff);
        SendMessageW(h, WM_DRAWITEM, id as usize, (&raw const item) as isize);
        assert_eq!(GetPixel(dc, r.left, r.top), 0x003d3531, "card {slot}");
        RestoreDC(dc, save);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gallery_starters_are_single_actor_editable_local_scenes() {
        let choices = scenes(Lang::En);
        assert_eq!(
            choices.iter().map(|c| c.name).collect::<Vec<_>>(),
            [
                "Studio",
                "Street corner",
                "Rainy bus stop",
                "Front seat",
                "Window seat",
                "Low street view",
                "Dusk bench",
                "Moonlight"
            ]
        );
        for item in &choices {
            assert!(item.scene.valid());
            assert_eq!(item.scene.figures.len(), 1);
            assert!(!item.scene.locks.pose);
        }
        let pixels = thumbnail(&choices[1].scene).unwrap();
        assert!(pixels.chunks_exact(4).any(|px| px != &pixels[..4]));
    }

    #[test]
    fn pose_choice_matches_a_single_edit_and_does_not_modify_the_original() {
        let mut s = Scene::default();
        s.figures.push(Figure::new(Pose::Stand, Gesture3::Cup));
        s.camera.yaw = 145.;
        s.light.power = 1.45;
        s.figures[0].garment.kind = GarmentKind::LongSleeve;
        let saved = s.clone();
        let choices = poses(Lang::Zh, Some(&s));
        assert_eq!(s, saved);
        assert_eq!(choices.len(), crate::reference_window::pose_choices().len());
        for (item, pose) in choices.iter().zip(crate::reference_window::pose_choices()) {
            let mut expected = s.clone();
            expected.apply(SceneEdit::Pose(0, pose));
            assert_eq!(item.scene, expected);
            assert!(preview(&item.scene, true).valid());
            assert!(preview(&item.scene, true).props.is_empty());
        }
        s.locks.pose = true;
        assert!(poses(Lang::Zh, Some(&s)).is_empty());
    }

    #[test]
    fn empty_slots_and_cancel_do_not_pick_an_actor() {
        let (_, incoming) = mpsc::channel();
        let gallery = Gallery {
            choices: poses(Lang::Ko, None),
            page: 1,
            images: vec![],
            incoming,
        };
        assert_eq!(gallery.index(FIRST), Some(COUNT));
        assert_eq!(
            gallery.index(FIRST + (crate::reference_window::pose_choices().len() - COUNT) as i32),
            None
        );
        assert_eq!(gallery.index(IDCANCEL), None);
        assert_eq!(gallery.index(NEXT), None);
    }
}
