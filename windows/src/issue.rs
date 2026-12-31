//! Explicit diagnostics preview. No automatic submissions or file access to artwork.
use super::*;
mod hardware;

use hardware::Hardware;
use migration::tr;
use publishing::{Form, Panel, caption, value};

const BOARD: i32 = 401;
const PEN: i32 = 402;
const DRIVER: i32 = 403;
const TOPIC: i32 = 404;
const STEPS: i32 = 405;
const EXPECTED: i32 = 406;
const ACTUAL: i32 = 407;
const PREVIEW: i32 = 408;
const MESSAGE: i32 = 409;
const AUTO: i32 = 410;

fn topic(l: Lang, i: usize) -> &'static str {
    tr(
        l,
        match i {
            1 => [
                "無法落筆",
                "无法落笔",
                "描画できない",
                "No strokes",
                "그려지지 않음",
            ],
            2 => ["筆壓異常", "笔压异常", "筆圧", "Pressure", "필압"],
            3 => ["落點偏移", "落点偏移", "座標のずれ", "Offset", "위치 오차"],
            4 => [
                "側鍵／滾輪",
                "侧键／滚轮",
                "ボタン・ホイール",
                "Buttons / wheel",
                "버튼 / 휠",
            ],
            5 => [
                "筆尾橡皮擦",
                "笔尾橡皮擦",
                "テール消しゴム",
                "Eraser end",
                "펜 지우개",
            ],
            6 => [
                "斷線／漏筆",
                "断线／漏笔",
                "線が途切れる",
                "Interrupted strokes",
                "선 끊김",
            ],
            7 => [
                "傾斜／旋轉",
                "倾斜／旋转",
                "傾き・回転",
                "Tilt / barrel rotation",
                "기울기 / 회전",
            ],
            8 => ["其他", "其他", "その他", "Other", "기타"],
            _ => [
                "繪圖設備相容性",
                "绘图设备兼容性",
                "ペンタブレットの互換性",
                "Tablet compatibility",
                "태블릿 호환성",
            ],
        },
    )
}
fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .map(|c| match c {
            '@' => '＠',
            '<' => '＜',
            '>' => '＞',
            '~' => '～',
            '\u{60}' => '｀',
            '[' => '［',
            ']' => '］',
            _ => c,
        })
        .take(260)
        .collect::<String>()
        .trim()
        .to_string()
}
fn list(set: &std::collections::BTreeSet<String>) -> String {
    set.iter()
        .take(6)
        .map(|s| s.as_str())
        .collect::<Vec<_>>()
        .join(" / ")
}
fn shown(s: &str) -> &str {
    if s.is_empty() { "—" } else { s }
}

struct Draft {
    lang: Lang,
    hardware: Hardware,
    source: &'static str,
    mode: Mode,
    tablet: Option<(i32, i32, bool)>,
    counts: String,
    copied: Option<bool>,
    preview: String,
}
impl Draft {
    fn text(&self, category: usize, fields: [String; 6], include: bool) -> String {
        let l = self.lang;
        let [board, pen, driver, steps, expected, actual] = fields.map(|f| clean(&f));
        let ask = tr(
            l,
            [
                "（請補充）",
                "（请补充）",
                "（ご記入ください）",
                "(please describe)",
                "(입력해 주세요)",
            ],
        );
        let prompt = |s: &String| {
            if s.is_empty() {
                ask.to_owned()
            } else {
                s.clone()
            }
        };
        let hw = &self.hardware;
        let mut lines = vec![
            format!("## Irism {} · {}", PRODUCT_VERSION, topic(l, category)),
            String::new(),
            format!(
                "- **{}**  {}",
                tr(
                    l,
                    ["重現步驟", "复现步骤", "再現手順", "Steps", "재현 방법"]
                ),
                prompt(&steps)
            ),
            format!(
                "- **{}**  {}",
                tr(
                    l,
                    [
                        "預期結果",
                        "预期结果",
                        "期待する動作",
                        "Expected",
                        "예상 동작"
                    ]
                ),
                prompt(&expected)
            ),
            format!(
                "- **{}**  {}",
                tr(
                    l,
                    ["實際結果", "实际结果", "実際の動作", "Actual", "실제 동작"]
                ),
                prompt(&actual)
            ),
            String::new(),
            "~~~text".to_owned(),
            format!(
                "Irism {PRODUCT_VERSION} | Windows build {} | {} | {}",
                shown(hw.windows.as_deref().unwrap_or("")),
                std::env::consts::ARCH,
                self.source
            ),
            format!("Tablet / display: {}", shown(&board)),
            format!("Pen: {}", shown(&pen)),
            format!("Installed tablet driver package(s): {}", shown(&driver)),
        ];
        if include {
            let drivers = list(&hw.drivers);
            lines.push(format!(
                "Windows PnP driver(s): {}",
                if hw.pnp {
                    shown(&drivers)
                } else {
                    "unavailable"
                }
            ));
            if !hw.components.is_empty() {
                lines.push(format!(
                    "Windows system components: {}",
                    list(&hw.components)
                ));
            }
            lines.push(format!(
                "WinTab DLL file version: {}",
                shown(hw.wintab.as_deref().unwrap_or(""))
            ));
        }
        if hw.dpi > 0 {
            lines.push(format!(
                "Displays: {} | Window scale: {:.0}%",
                hw.monitors,
                hw.dpi as f32 * 100. / 96.
            ));
        }
        let status = match (self.mode, self.tablet) {
            (_, Some((lo, hi, tilt))) => {
                format!("open | pressure axis {lo}..{hi} | tilt axis available={tilt}")
            }
            (Mode::Ink, None) => "not requested".into(),
            (Mode::WinTab, None) => "not opened; Ink fallback".into(),
            (Mode::Auto, None) => "not opened".into(),
        };
        lines.push(format!(
            "Selected mode: {} | WinTab context: {status}",
            self.mode.value()
        ));
        lines.push(self.counts.clone());
        lines.push("~~~".into());
        lines.push(tr(l,[
            "統計只涵蓋本次試筆。未觀測到訊號不代表硬體不支援，間隔不等於延遲。",
            "统计仅含本次试笔。未观察到信号不代表硬件不支持，间隔不等于延迟。",
            "今回の試し描きのみの集計です。未検出は非対応を意味しません。間隔は遅延の測定値ではありません。",
            "Live test only. Missing samples do not prove lack of support. Intervals do not measure latency.",
            "이번 테스트만 집계합니다. 미검출은 미지원을 뜻하지 않으며 간격은 지연 측정값이 아닙니다."
        ]).into());
        lines.join("\r\n")
    }
    fn form(&self) -> Form {
        let l = self.lang;
        let mut f = Form::new(
            tr(
                l,
                [
                    "相容性回報",
                    "兼容性反馈",
                    "互換性レポート",
                    "Compatibility report",
                    "호환성 보고",
                ],
            ),
            444,
            309,
        );
        f.label(430,[10,7,425,22],tr(l,[
          "請核對裝置與驅動版本，可自行修改或清空。只複製下方預覽，不會送出。請勿填入序號、帳號或私人資料。",
          "请核对设备与驱动版本，可修改或清空。仅复制下方预览，不会发送。请勿填入序列号、账号或私人信息。",
          "機種とバージョンは修正・削除できます。下のプレビューだけをコピーします。シリアル番号や個人情報は記入しないでください。",
          "Check or edit the detected values. Only the preview is copied. Nothing is submitted. Omit serial numbers and personal information.",
          "기기 및 버전을 확인하거나 지우세요. 미리 보기만 복사하며 전송하지 않습니다. 개인 정보는 입력하지 마세요."
        ]));
        f.label(
            431,
            [10, 33, 62, 14],
            tr(l, ["問題", "问题", "症状", "Issue", "문제"]),
        );
        f.control(
            0x85,
            TOPIC,
            WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
            [75, 30, 125, 140],
            "",
        );
        f.control(
            0x80,
            AUTO,
            WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            [210, 30, 222, 17],
            tr(
                l,
                [
                    "附上系統驅動與 WinTab 版本",
                    "附上系统驱动与 WinTab 版本",
                    "システムと WinTab のバージョンを含める",
                    "Include PnP and WinTab versions",
                    "시스템 및 WinTab 버전 포함",
                ],
            ),
        );
        for (id, y, title, initial) in [
            (
                BOARD,
                52,
                [
                    "繪圖板／螢幕",
                    "绘图板／屏幕",
                    "タブレット",
                    "Tablet",
                    "태블릿",
                ],
                list(&self.hardware.models),
            ),
            (
                PEN,
                72,
                ["筆型號", "笔型号", "ペン", "Pen model", "펜 모델"],
                list(&self.hardware.pens),
            ),
            (
                DRIVER,
                92,
                ["驅動套件", "驱动套件", "ドライバー", "Driver", "드라이버"],
                list(&self.hardware.packages),
            ),
            (
                STEPS,
                112,
                ["重現步驟", "复现步骤", "再現手順", "Steps", "재현 방법"],
                String::new(),
            ),
            (
                EXPECTED,
                132,
                [
                    "預期結果",
                    "预期结果",
                    "期待する動作",
                    "Expected",
                    "예상 동작",
                ],
                String::new(),
            ),
            (
                ACTUAL,
                152,
                ["實際結果", "实际结果", "実際の動作", "Actual", "실제 동작"],
                String::new(),
            ),
        ] {
            f.label(id + 50, [10, y + 2, 64, 14], tr(l, title));
            f.edit(id, [75, y, 357, 16], &initial);
        }
        f.label(
            432,
            [10, 173, 423, 13],
            tr(
                l,
                [
                    "GitHub Issue 預覽 · 不含筆跡或裝置識別碼",
                    "GitHub Issue 预览 · 不含笔迹或设备标识码",
                    "GitHub Issue プレビュー（筆跡・端末 ID なし）",
                    "GitHub Issue preview · no strokes or device IDs",
                    "GitHub Issue 미리 보기 · 필적 및 기기 ID 제외",
                ],
            ),
        );
        f.control(
            0x81,
            PREVIEW,
            WS_TABSTOP
                | WS_BORDER
                | WS_VSCROLL
                | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32,
            [10, 186, 422, 84],
            "",
        );
        f.label(
            MESSAGE,
            [10, 278, 236, 24],
            tr(
                l,
                [
                    "複製後請貼到 GitHub Issue。",
                    "复制后请粘贴至 GitHub Issue。",
                    "コピーした内容を Issue に貼り付けます。",
                    "Paste the copied report into a GitHub issue.",
                    "복사 후 GitHub 이슈에 붙여 넣으세요.",
                ],
            ),
        );
        f.button(
            IDCANCEL,
            [249, 279, 59, 20],
            tr(l, ["取消", "取消", "閉じる", "Close", "닫기"]),
        );
        f.button(
            IDOK,
            [314, 279, 118, 20],
            tr(
                l,
                [
                    "複製 Issue 內容",
                    "复制 Issue 内容",
                    "Issue 用にコピー",
                    "Copy for GitHub",
                    "이슈 내용 복사",
                ],
            ),
        );
        f
    }
    unsafe fn refresh(&mut self, h: HWND) {
        let values = [BOARD, PEN, DRIVER, STEPS, EXPECTED, ACTUAL].map(|id| value(h, id));
        let i = SendDlgItemMessageW(h, TOPIC, CB_GETCURSEL, 0, 0).max(0) as usize;
        let include = SendDlgItemMessageW(h, AUTO, BM_GETCHECK, 0, 0) == 1;
        self.preview = self.text(i, values, include);
        caption(h, PREVIEW, &self.preview);
        if self.copied.is_some() {
            self.copied = None;
            caption(h, MESSAGE, "");
        }
    }
    unsafe fn copy(&mut self, h: HWND, publish: impl FnOnce(HWND, &str) -> bool) {
        let ok = publish(h, &self.preview);
        self.copied = Some(ok);
        if ok {
            EndDialog(h, IDOK as isize);
        } else {
            caption(
                h,
                MESSAGE,
                self.lang.text(
                    "剪貼簿忙碌，請重試或手動複製預覽。",
                    "再試行するか手動でコピーしてください。",
                    "Clipboard busy. Retry or copy the preview manually.",
                ),
            );
            SetFocus(GetDlgItem(h, PREVIEW));
            SendDlgItemMessageW(
                h,
                PREVIEW,
                windows_sys::Win32::UI::Controls::EM_SETSEL,
                0,
                -1,
            );
        }
    }
}
impl Panel for Draft {
    unsafe fn event(&mut self, h: HWND, m: u32, w: usize, _: isize) -> isize {
        match m {
            WM_INITDIALOG => {
                for i in 0..=8 {
                    SendDlgItemMessageW(
                        h,
                        TOPIC,
                        CB_ADDSTRING,
                        0,
                        wide(topic(self.lang, i)).as_ptr() as isize,
                    );
                }
                SendDlgItemMessageW(h, TOPIC, CB_SETCURSEL, 0, 0);
                SendDlgItemMessageW(h, AUTO, BM_SETCHECK, 1, 0);
                for id in [BOARD, PEN, DRIVER, STEPS, EXPECTED, ACTUAL] {
                    SendDlgItemMessageW(
                        h,
                        id,
                        windows_sys::Win32::UI::Controls::EM_SETLIMITTEXT,
                        260,
                        0,
                    );
                }
                self.refresh(h);
                SetFocus(GetDlgItem(h, TOPIC));
                return 0;
            }
            WM_CLOSE => {
                EndDialog(h, 0);
            }
            WM_COMMAND => {
                let id = w as u16 as i32;
                let code = (w >> 16) as u32;
                match id {
                    IDCANCEL => {
                        EndDialog(h, 0);
                    }
                    IDOK if code == 0 => {
                        self.copy(h, |owner, text| clipboard::publish_plain_text(owner, text))
                    }
                    AUTO if code == 0 => self.refresh(h),
                    TOPIC if code == CBN_SELCHANGE => self.refresh(h),
                    BOARD | PEN | DRIVER | STEPS | EXPECTED | ACTUAL if code == EN_CHANGE => {
                        self.refresh(h)
                    }
                    _ => return 0,
                }
            }
            _ => return 0,
        }
        1
    }
}

pub(super) unsafe fn show(
    h: HWND,
    lang: Lang,
    mode: Mode,
    tablet: Option<(i32, i32, bool)>,
    source: &'static str,
    counts: String,
) -> Result<Option<bool>, String> {
    let mut data = Draft {
        lang,
        hardware: Hardware::read(h),
        source,
        mode,
        tablet,
        counts,
        copied: None,
        preview: String::new(),
    };
    data.form().show(h, true, &mut data)?;
    Ok(data.copied)
}
