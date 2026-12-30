//! Camera-only contact sheet. The worker receives one detached scene and no
//! HWND, document or editor reference. Choosing a cell returns just its lens.
use super::*;
use crate::publishing::{self, Form, Panel};
use irism_core::reference::{Camera, CameraFreedom, Quality, alternate_views, interpret_scene};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
    mpsc,
};
use windows_sys::Win32::UI::{
    Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_SELECTED, WM_MOUSELEAVE},
    Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
};

const CELL: i32 = 38600;
const PREV: i32 = CELL + 6;
const NEXT: i32 = PREV + 1;
const STATUS: i32 = NEXT + 1;
const N: usize = 6;
const TIMER: usize = 204;
const HOVER_CELL: u32 = WM_APP + 202;

fn dimensions(aspect: f32) -> (usize, usize) {
    let a = if aspect.is_finite() && aspect > 0. {
        aspect
    } else {
        1.
    };
    let width = (240. * a).round().clamp(1., 320.) as usize;
    (width, (width as f32 / a).round().clamp(1., 240.) as usize)
}

pub(super) fn freedom(base: &Scene) -> CameraFreedom {
    if base.description.trim().is_empty() {
        return CameraFreedom {
            direction: true,
            elevation: true,
            distance: true,
            roll: true,
        };
    }
    // Use the text only for the degrees of freedom. The study's generated
    // figures, lights and props must never replace the artist's own edits.
    interpret_scene(&base.description)
        .as_ref()
        .map(CameraFreedom::from)
        .unwrap_or(CameraFreedom {
            direction: false,
            elevation: false,
            distance: false,
            roll: false,
        })
}

pub(super) fn candidates(
    base: &Scene,
    allowed: CameraFreedom,
    page: u32,
    cancelled: impl Fn() -> bool,
) -> Vec<Camera> {
    let mut out = vec![base.camera];
    if base.locks.camera || !(allowed.direction || allowed.elevation || allowed.distance) {
        return out;
    }
    if cancelled() {
        return out;
    }
    // Keep the core's exclusions, framing, head visibility, clearance and
    // ranking checks for every proposal, including side and reverse angles.
    // Avoid looking through sets, or overriding any ambiguous prompt.
    let orbit = allowed.direction
        && allowed.distance
        && allowed.elevation
        && (base.props.is_empty() || base.figures_only)
        && !base.figures.is_empty()
        && (base.description.trim().is_empty()
            || interpret_scene(&base.description).is_ok_and(|study| {
                study.exclusions.is_empty()
                    && study.unsupported.is_empty()
                    && study.free_direction
                    && study.free_distance
                    && study.free_elevation
                    && !study.uncertain
            }));
    let mut pool = Vec::with_capacity(36);
    for attempt in 0..if orbit { 12u32 } else { 10u32 } {
        if cancelled() {
            return out;
        }
        let seed = page
            .wrapping_mul(0x9e3779b9)
            .wrapping_add(0x83b8e5a1)
            .wrapping_add(attempt.wrapping_mul(0x85157af5));
        let mut anchor = base.clone();
        let mut free = allowed;
        if orbit && attempt >= 10 {
            // Give the core an upper-body framing as well as its full-body
            // fits. It can still reject the shot or move its free axes.
            use irism_core::reference::{Joint, Vec3};
            let centre = base
                .figures
                .iter()
                .fold(Vec3::ZERO, |sum, f| sum + f.world(f.joint(Joint::Chest)))
                / base.figures.len() as f32;
            let extent = base
                .figures
                .iter()
                .map(|f| f.world(f.joint(Joint::Head)).distance(centre) + 0.19 * f.scale)
                .fold(0.0_f32, f32::max);
            anchor.camera.focus = centre;
            anchor.camera.fov = if attempt == 10 { 39. } else { 55. };
            anchor.camera.distance =
                (extent * 1.25 / (0.5 * anchor.camera.fov.to_radians()).tan()).clamp(0.45, 40.);
            free.distance = false;
        } else if orbit && attempt >= 6 {
            // Unlike a post-hoc camera rotation, the locked azimuth is
            // supplied *before* core fitting and visibility checks.
            let side = if attempt % 2 == 0 { 1. } else { -1. };
            let span = if attempt >= 8 { 149. } else { 62. };
            anchor.camera.yaw = side * (span + ((seed >> 16) % 23) as f32);
            free.direction = false;
        }
        for shot in alternate_views(&anchor, free, seed) {
            let c = shot.camera;
            if out.iter().chain(&pool).any(|b| {
                (b.yaw - c.yaw).abs() < 2.
                    && (b.pitch - c.pitch).abs() < 1.5
                    && (b.distance - c.distance).abs() < 0.05
                    && (b.roll - c.roll).abs() < 1.5
                    && (b.fov - c.fov).abs() < 1.5
                    && b.focus.distance(c.focus) < 0.035
            }) {
                continue;
            }
            pool.push(c);
        }
    }
    // A dolly/zoom can have vastly different settings and still look like
    // the same thumbnail. Compare the actual framing at the focal plane.
    let gate = |c: Camera| (c.distance * (0.5 * c.fov.to_radians()).tan()).max(0.001);
    let gap = |a: Camera, b: Camera| {
        let yaw = ((a.yaw - b.yaw + 180.).rem_euclid(360.) - 180.).abs();
        (yaw / 55.).min(1.8).powi(2)
            + ((a.pitch - b.pitch) / 30.).powi(2)
            + ((gate(a) / gate(b)).ln() / 0.33).clamp(-1.4, 1.4).powi(2)
            + ((a.roll - b.roll) / 35.).powi(2)
            + ((a.fov - b.fov) / 52.).powi(2)
    };
    let closest = pool.iter().copied().map(gate).fold(f32::INFINITY, f32::min);
    while out.len() < N && !pool.is_empty() {
        let score = |c: Camera| {
            let distinct = out
                .iter()
                .map(|&b| gap(c, b))
                .fold(f32::INFINITY, f32::min)
                .sqrt();
            // Prefer a tighter composition first, then reward a distinct
            // scale without filling the sheet with distant figures.
            let proximity = closest / gate(c);
            let yaw = |v: Camera| (v.yaw + 180.).rem_euclid(360.) - 180.;
            let novelty = |test: fn(f32) -> bool| {
                test(yaw(c)) && !out.iter().copied().any(|other| test(yaw(other)))
            };
            let rear = if orbit && novelty(|v| v.abs() > 120.) {
                1.1
            } else {
                0.
            };
            let side = if novelty(|v| v < -20.) || novelty(|v| v > 20.) {
                0.4
            } else {
                0.
            };
            let pitch = if c.pitch < -6. && out.iter().all(|v| v.pitch >= -6.)
                || c.pitch > 22. && out.iter().all(|v| v.pitch <= 22.)
            {
                0.5
            } else {
                0.
            };
            if out.len() == 1 {
                3.8 * proximity + 0.38 * distinct
            } else {
                distinct + 0.46 * proximity + rear + side + pitch
            }
        };
        let best = (0..pool.len())
            .max_by(|&i, &j| score(pool[i]).total_cmp(&score(pool[j])))
            .unwrap();
        out.push(pool.swap_remove(best));
    }
    out
}

struct Shot {
    camera: Camera,
    bgr: Arc<[u8]>,
}
fn image(base: &Scene, camera: Camera, size: (usize, usize)) -> Option<Arc<[u8]>> {
    let mut pixels = base.render(camera, size.0, size.1, Quality::Drag);
    if pixels.len() != size.0 * size.1 * 4 {
        return None;
    }
    for p in pixels.chunks_exact_mut(4) {
        p.swap(0, 2);
    }
    Some(pixels.into())
}
enum Update {
    Ready(usize, Shot),
    Done(usize),
}
struct Sheet {
    l: Lang,
    size: (usize, usize),
    page: u32,
    serial: Arc<AtomicU64>,
    request: mpsc::Sender<(u64, u32)>,
    results: mpsc::Receiver<(u64, Update)>,
    cards: [Option<Shot>; N],
    done: bool,
    hot: Option<usize>,
    chosen: Option<Camera>,
    failure: bool,
}
impl Drop for Sheet {
    fn drop(&mut self) {
        self.serial.fetch_add(1, Ordering::Relaxed);
    }
}

fn label(l: Lang, slot: usize, page: u32) -> String {
    if slot == 0 {
        format!(
            "1   {}",
            five(l, ["原構圖", "原构图", "元の構図", "Original", "원본 구도"])
        )
    } else {
        format!(
            "{}   {} {:02}",
            slot + 1,
            five(l, ["構圖", "构图", "構図", "View", "구도"]),
            page as u64 * 5 + slot as u64
        )
    }
}

fn form(l: Lang) -> Form {
    let mut f = Form::new(
        five(
            l,
            [
                "比較構圖",
                "比较构图",
                "構図を比較",
                "Compare compositions",
                "구도 비교",
            ],
        ),
        450,
        282,
    );
    f.label(STATUS, [11, 8, 428, 14], "");
    for i in 0..N {
        f.control(
            0x80,
            CELL + i as i32,
            BS_OWNERDRAW as u32 | WS_TABSTOP,
            [
                11 + (i % 3) as u16 * 144,
                24 + (i / 3) as u16 * 113,
                140,
                109,
            ],
            &label(l, i, 0),
        );
    }
    f.button(
        PREV,
        [11, 254, 72, 19],
        five(l, ["上一組", "上一组", "前の組", "Previous", "이전 묶음"]),
    );
    f.button(
        NEXT,
        [89, 254, 72, 19],
        five(l, ["再一組", "再一组", "次の組", "More views", "다음 묶음"]),
    );
    f.button(
        IDCANCEL,
        [368, 254, 71, 19],
        five(l, ["取消", "取消", "キャンセル", "Cancel", "취소"]),
    );
    f
}

fn number(key: u16) -> Option<i32> {
    match key {
        VK_1..=VK_6 => Some(CELL + (key - VK_1) as i32),
        VK_NUMPAD1..=VK_NUMPAD6 => Some(CELL + (key - VK_NUMPAD1) as i32),
        _ => None,
    }
}
unsafe extern "system" fn key_proc(
    h: HWND,
    m: u32,
    w: WPARAM,
    p: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if m == WM_NCDESTROY {
        RemoveWindowSubclass(h, Some(key_proc), id);
    }
    if (CELL..PREV).contains(&(id as i32)) {
        if m == WM_MOUSEMOVE {
            let mut tracker = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: h,
                dwHoverTime: 0,
            };
            if TrackMouseEvent(&mut tracker) != 0 {
                SendMessageW(GetParent(h), HOVER_CELL, id, 1);
            }
        } else if m == WM_MOUSELEAVE {
            SendMessageW(GetParent(h), HOVER_CELL, id, 0);
        }
    }
    if m == WM_KEYDOWN
        && !pressed(VK_CONTROL)
        && !pressed(VK_MENU)
        && let Some(cell) = number(w as u16)
    {
        let owner = GetParent(h);
        SendMessageW(
            owner,
            WM_COMMAND,
            cell as usize,
            GetDlgItem(owner, cell) as isize,
        );
        return 0;
    }
    DefSubclassProc(h, m, w, p)
}

impl Sheet {
    fn start(l: Lang, base: Scene, size: (usize, usize)) -> Result<Self, String> {
        let (request, jobs) = mpsc::channel::<(u64, u32)>();
        let (send, results) = mpsc::sync_channel(N + 1);
        let serial = Arc::new(AtomicU64::new(0));
        let active = serial.clone();
        thread::Builder::new()
            .name("irism-camera-sheet".into())
            .spawn(move || {
                let mut allowed = None;
                let mut original = None;
                while let Ok((version, page)) = jobs.recv() {
                    let cancelled = || active.load(Ordering::Relaxed) != version;
                    if cancelled() {
                        continue;
                    }
                    let mut count = 0;
                    // Let the artist see the current framing while we score
                    // alternatives. It is identical across contact sheets.
                    if let Some(bgr) = original
                        .get_or_insert_with(|| image(&base, base.camera, size))
                        .clone()
                    {
                        if send
                            .send((
                                version,
                                Update::Ready(
                                    0,
                                    Shot {
                                        camera: base.camera,
                                        bgr,
                                    },
                                ),
                            ))
                            .is_err()
                        {
                            return;
                        }
                        count = 1;
                    }
                    if cancelled() {
                        continue;
                    }
                    let cameras = candidates(
                        &base,
                        *allowed.get_or_insert_with(|| freedom(&base)),
                        page,
                        cancelled,
                    );
                    for (i, camera) in cameras.into_iter().enumerate().skip(1) {
                        if cancelled() {
                            break;
                        }
                        let Some(bgr) = image(&base, camera, size) else {
                            continue;
                        };
                        if cancelled() {
                            break;
                        }
                        if send
                            .send((version, Update::Ready(i, Shot { camera, bgr })))
                            .is_err()
                        {
                            return;
                        }
                        count += 1;
                    }
                    if !cancelled() && send.send((version, Update::Done(count))).is_err() {
                        return;
                    }
                }
            })
            .map_err(|err| err.to_string())?;
        Ok(Self {
            l,
            size,
            page: 0,
            serial,
            request,
            results,
            cards: Default::default(),
            done: false,
            hot: None,
            chosen: None,
            failure: false,
        })
    }

    unsafe fn refresh(&mut self, h: HWND) {
        self.done = false;
        self.cards = Default::default();
        let version = self.serial.fetch_add(1, Ordering::Relaxed) + 1;
        for i in 0..N {
            let child = GetDlgItem(h, CELL + i as i32);
            SetWindowTextW(child, wide(&label(self.l, i, self.page)).as_ptr());
            InvalidateRect(child, null_mut(), 0);
        }
        publishing::enable(h, PREV, self.page != 0);
        publishing::enable(h, NEXT, self.page < u32::MAX);
        self.status(h, N);
        if self.request.send((version, self.page)).is_err() || SetTimer(h, TIMER, 32, None) == 0 {
            self.failure = true;
            EndDialog(h, 0);
        }
    }

    unsafe fn status(&self, h: HWND, count: usize) {
        let msg = if self.done && count < N {
            five(
                self.l,
                [
                    "僅顯示符合條件的鏡頭。Esc 取消",
                    "仅显示符合条件的镜头。Esc 取消",
                    "条件を満たす構図のみ表示。Esc でキャンセル",
                    "Only matching views are available. Esc to cancel.",
                    "조건에 맞는 구도만 표시됩니다. Esc 취소",
                ],
            )
        } else {
            five(
                self.l,
                [
                    "點選或按 1–6 套用鏡頭，Esc 取消",
                    "点击或按 1–6 应用镜头，Esc 取消",
                    "クリックまたは 1–6 で構図を適用。Esc でキャンセル",
                    "Click or press 1–6 to apply a camera. Esc to cancel.",
                    "클릭 또는 1–6으로 적용, Esc 취소",
                ],
            )
        };
        publishing::caption(
            h,
            STATUS,
            &format!("{:02}    ·    {msg}", self.page as u64 + 1),
        );
    }

    unsafe fn draw(&self, item: &DRAWITEMSTRUCT, i: usize) {
        let dc = item.hDC;
        let saved = SaveDC(dc);
        let mut r = item.rcItem;
        let height = r.bottom - r.top;
        let active = item.itemState & (ODS_SELECTED | ODS_FOCUS) != 0 || self.hot == Some(i);
        let ink = if active { 0x91d9ef } else { 0xd8dee6 };
        paint::fill(dc, r, if active { 0x82d2e8 } else { 0x55595f });
        let pad = (height / 100).max(1);
        InflateRect(&mut r, -pad, -pad);
        paint::fill(dc, r, if active { 0x293f50 } else { 0x232529 });
        SetBkMode(dc, TRANSPARENT as i32);
        let mut title = r;
        title.top = title.bottom - height / 7;
        r.bottom = title.top;
        let font = (height / 14).max(10);
        paint::label(
            dc,
            title,
            &label(self.l, i, self.page),
            ink,
            font,
            true,
            true,
        );
        if let Some(shot) = &self.cards[i] {
            let (w, h) = self.size;
            let scale =
                ((r.right - r.left) as f32 / w as f32).min((r.bottom - r.top) as f32 / h as f32);
            let x = (w as f32 * scale).round().max(1.) as i32;
            let y = (h as f32 * scale).round().max(1.) as i32;
            let image = rect((r.left + r.right - x) / 2, (r.top + r.bottom - y) / 2, x, y);
            paint::dib(
                dc,
                image,
                w as i32,
                h as i32,
                shot.bgr.as_ptr().cast(),
                true,
            );
        } else {
            paint::label(
                dc,
                r,
                if self.done { "—" } else { "…" },
                0xabb4c1,
                font,
                false,
                true,
            );
        }
        if saved != 0 {
            RestoreDC(dc, saved);
        }
    }

    unsafe fn poll(&mut self, h: HWND) {
        loop {
            let (generation, event) = match self.results.try_recv() {
                Ok(event) => event,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.failure = true;
                    EndDialog(h, 0);
                    break;
                }
            };
            if generation != self.serial.load(Ordering::Relaxed) {
                continue;
            }
            match event {
                Update::Ready(i, shot) => {
                    self.cards[i] = Some(shot);
                    InvalidateRect(GetDlgItem(h, CELL + i as i32), null_mut(), 0);
                }
                Update::Done(count) => {
                    KillTimer(h, TIMER);
                    self.done = true;
                    if count == 0 {
                        self.failure = true;
                        EndDialog(h, 0);
                        break;
                    }
                    self.status(h, count);
                    for (i, card) in self.cards.iter().enumerate() {
                        if card.is_none() {
                            InvalidateRect(GetDlgItem(h, CELL + i as i32), null_mut(), 0);
                        }
                    }
                    break;
                }
            }
        }
    }
}

impl Panel for Sheet {
    unsafe fn event(&mut self, h: HWND, m: u32, w: WPARAM, p: LPARAM) -> isize {
        match m {
            WM_INITDIALOG => {
                for k in (CELL..=NEXT).chain([IDCANCEL]) {
                    SetWindowSubclass(GetDlgItem(h, k), Some(key_proc), k as usize, 0);
                }
                self.refresh(h);
            }
            WM_DRAWITEM if p != 0 && (CELL..PREV).contains(&(w as i32)) => {
                self.draw(&*(p as *const DRAWITEMSTRUCT), (w as i32 - CELL) as usize);
            }
            WM_TIMER if w == TIMER => self.poll(h),
            HOVER_CELL if (CELL..PREV).contains(&(w as i32)) => {
                let i = w - CELL as usize;
                let next = if p != 0 {
                    Some(i)
                } else {
                    self.hot.filter(|&k| k != i)
                };
                if next != self.hot {
                    for slot in self.hot.into_iter().chain(next) {
                        InvalidateRect(GetDlgItem(h, CELL + slot as i32), null_mut(), 0);
                    }
                    self.hot = next;
                }
            }
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_COMMAND if w >> 16 == 0 => {
                let id = if w as i32 == IDOK {
                    GetDlgCtrlID(GetFocus())
                } else {
                    w as i32
                };
                if id == IDCANCEL {
                    EndDialog(h, 0);
                } else if id == PREV || id == NEXT {
                    let page = if id == NEXT {
                        self.page.saturating_add(1)
                    } else {
                        self.page.saturating_sub(1)
                    };
                    if self.page != page {
                        self.page = page;
                        self.refresh(h);
                        SetFocus(GetDlgItem(h, CELL));
                    }
                } else if (CELL..PREV).contains(&id) {
                    if let Some(shot) = &self.cards[(id - CELL) as usize] {
                        self.chosen = Some(shot.camera);
                        EndDialog(h, 1);
                    }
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
    h: HWND,
    l: Lang,
    base: &Scene,
    aspect: f32,
) -> Result<Option<Camera>, String> {
    if base.locks.camera {
        return Err(five(
            l,
            [
                "請先解除鏡頭鎖定。",
                "请先解除镜头锁定。",
                "カメラのロックを解除してください。",
                "Unlock the camera first.",
                "먼저 카메라 잠금을 해제하세요.",
            ],
        )
        .into());
    }
    let mut sheet = Sheet::start(l, base.clone(), dimensions(aspect))?;
    let result = form(l).show(h, true, &mut sheet)?;
    if sheet.failure {
        return Err(five(
            l,
            [
                "無法顯示構圖預覽。",
                "无法显示构图预览。",
                "構図を表示できません。",
                "Cannot preview these views.",
                "구도를 미리 볼 수 없습니다.",
            ],
        )
        .into());
    }
    Ok(if result == 1 { sheet.chosen } else { None })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn six_views_replay_without_altering_the_current_scene() {
        let mut base = Scene::default();
        base.figures_only = true;
        base.figures[0].yaw = 27.;
        base.light.position.x += 0.4;
        let original = base.clone();
        let views = candidates(&base, freedom(&base), 0, || false);
        assert_eq!(views.len(), 6);
        assert_eq!(views[0], base.camera);
        assert!(
            views.iter().any(|c| c.yaw.abs() > 120.),
            "missing reverse view: {views:?}"
        );
        assert!(views.iter().any(|c| c.yaw < -20.));
        assert!(views.iter().any(|c| c.yaw > 20.));
        let gate = |c: &Camera| c.distance * (c.fov.to_radians() * 0.5).tan();
        assert!(
            views.iter().any(|c| gate(c) < 0.8 * gate(&base.camera)),
            "no nearer framing: {views:?}"
        );
        for (i, c) in views.iter().enumerate() {
            assert!(!views[..i].contains(c));
        }
        assert_ne!(views, candidates(&base, freedom(&base), 1, || false));
        assert_eq!(views, candidates(&base, freedom(&base), 0, || false));
        assert_eq!(base, original);
    }

    #[test]
    fn freely_explored_cameras_still_obey_framing_exclusions() {
        let study = interpret_scene("一個人站立，不要特寫，不要俯視").unwrap();
        let base = &study.scenes[0];
        let allowed = CameraFreedom::from(&study);
        let views = candidates(base, allowed, 1, || false);
        assert!(views.len() > 1);
        for c in views.iter().skip(1) {
            assert!(
                c.distance >= 2.48 && c.pitch <= 0.5,
                "excluded camera {c:?}"
            );
        }
    }

    #[test]
    fn contact_sheet_respects_constraints_and_cancel() {
        let mut base = interpret_scene("兩個人坐在車子前座，鏡頭從後方拍")
            .unwrap()
            .scenes
            .remove(0);
        let allowed = freedom(&base);
        assert!(!allowed.direction);
        for c in candidates(&base, allowed, 0, || false) {
            assert_eq!(c.yaw, base.camera.yaw);
        }
        assert_eq!(candidates(&base, allowed, 0, || true), vec![base.camera]);
        base.locks.camera = true;
        assert!(unsafe { choose(null_mut(), Lang::Zh, &base, 1.) }.is_err());
    }

    #[test]
    fn sheet_uses_canvas_ratio_and_maps_both_digit_rows() {
        assert_eq!(dimensions(16. / 9.), (320, 180));
        assert_eq!(dimensions(2. / 3.), (160, 240));
        assert_eq!(dimensions(f32::NAN), (240, 240));
        for i in 0..6u16 {
            assert_eq!(number(VK_1 + i), Some(CELL + i as i32));
            assert_eq!(number(VK_NUMPAD1 + i), Some(CELL + i as i32));
        }
        assert_eq!(number(VK_ESCAPE), None);
        assert_eq!(number(VK_7), None);
    }
}
