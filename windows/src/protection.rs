use super::*;
use dialogs::{pick_file, prompt};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

pub(super) fn explain(l: Lang, err: PublicPngError) -> String {
    use PublicPngError::*;
    match err {
        InvalidId => l.text("作者 ID 限 1–32 個英數字、- 或 _。", "作者 ID は半角英数字、-、_ の 1～32 文字です。", "Use 1–32 characters from A–Z, a–z, 0–9, - and _.").into(),
        Capacity(n) if n == attribution::MIN_SIDE.pow(2) => l.text("增強署名需要寬、高各至少 512 像素，且圖中需有足夠分布均勻的全不透明區域。","強化署名には縦横各512ピクセル以上と、画像全体に十分な不透明領域が必要です。","Enhanced attribution needs at least 512 pixels on both sides and sufficient fully opaque areas across the image.").into(),
        Capacity(n) => format!("{} {n}", l.text("全不透明像素不足。此 ID 所需像素數為", "完全に不透明な画素が不足しています。必要な画素数は", "Too few fully opaque pixels. This ID requires")),
        InvalidPath => l.text("請另選新 PNG 檔名。","新しい PNG ファイル名を選んでください。","Choose a new PNG filename.").into(),
        Unsupported => l.text("無法讀取。請選擇完整、非交錯的 8 位元 RGB 或 RGBA 靜態 PNG。","読み取れません。非インターレースの 8 ビット RGB または RGBA の静止 PNG を選んでください。","Could not read this file. Choose a complete, non-interlaced 8-bit RGB or RGBA still PNG.").into(),
        Io(e) if e.kind()==std::io::ErrorKind::AlreadyExists => l.text("檔案已存在，未覆寫。請使用新檔名。","既存ファイルは上書きしません。新しい名前を選んでください。","File exists. Choose a new name to avoid overwriting it.").into(),
        Io(e) => e.to_string(),
    }
}

struct Report {
    png: Option<PublicPngInfo>,
    enhanced: Option<Option<String>>,
}

pub(super) struct ReadJob {
    name: String,
    cancel: Arc<AtomicBool>,
    handle: thread::JoinHandle<Result<Report, PublicPngError>>,
}

impl Report {
    fn read(path: &Path, stop: &AtomicBool) -> Result<Self, PublicPngError> {
        let png = irism_core::read_public_png(path).ok();
        let enhanced = match attribution::read_file_cancellable(path, stop) {
            Ok(id) => Some(id),
            Err(_) if png.is_some() => None,
            Err(e) => return Err(e),
        };
        Ok(Self { png, enhanced })
    }

    fn describe(&self, l: Lang) -> (String, bool) {
        let missing = l.text(
            "未讀到完整 ID",
            "完全な ID は見つかりません",
            "No intact ID found",
        );
        let mut lines = Vec::new();
        if let Some(info) = &self.png {
            lines.push(format!(
                "{}  ·  {}",
                l.text("原版 PNG 署名", "従来の PNG 署名", "Legacy PNG ID"),
                info.author_id.as_deref().unwrap_or(missing)
            ));
        }
        let id = match &self.enhanced {
            Some(value) => value.as_deref().unwrap_or(missing),
            None => l.text("無法檢查", "確認できません", "Could not check"),
        };
        lines.push(format!(
            "{}  ·  {id}",
            l.text("增強追溯 ID", "追跡強化 ID", "Extra tracing ID")
        ));
        let conflict = matches!(
            (self.png.as_ref().and_then(|p|p.author_id.as_deref()), self.enhanced.as_ref().and_then(|p|p.as_deref())),
            (Some(a), Some(b)) if a != b
        );
        if conflict {
            lines.push(
                l.text(
                    "兩個 ID 不一致，請另行核對原稿及發布紀錄。",
                    "2つの ID が一致しません。原稿と公開履歴をご確認ください。",
                    "The IDs differ. Check the original artwork and publication history.",
                )
                .into(),
            );
        }
        if let Some(info) = &self.png {
            lines.push(
                if info.no_training_notice {
                    NO_TRAINING_NOTICE
                } else {
                    l.text(
                        "未找到 Irism 禁止 AI 訓練聲明",
                        "Irism の AI 学習禁止声明なし",
                        "No Irism AI training notice found",
                    )
                }
                .into(),
            );
        }
        lines.push(String::new());
        lines.push(l.text("裁切、縮放或壓縮可能使署名遺失。ID 與聲明可被修改或移除，無法證明著作權或阻止訓練。","切り抜き・拡縮・圧縮により署名が失われることがあります。ID と声明は変更・削除でき、著作権の証明や学習の防止はできません。","Cropping, resizing or compression may erase a mark. Anyone can change or remove the ID and notice. They cannot prove ownership or prevent training.").into());
        (lines.join("\n"), conflict)
    }
}

impl App {
    pub(super) unsafe fn public_png(&mut self, h: HWND) -> Result<(), String> {
        let l = self.work.lang();
        let note = l.text(
            "另存本頁透明 PNG，排除輔助層。只在全不透明像素的藍色通道調整最多 1 級。\n\nID 可公開讀取、移除或仿造，縮放或轉檔後可能遺失。請勿使用個資。ID 無法證明著作權，聲明也無法阻止 AI 訓練。\n\n要在 PNG 中附加以下文字聲明嗎？",
            "現在のページを透過 PNG として新規保存し、補助レイヤーは除外します。完全に不透明な画素の青成分のみ最大 1 段階変わります。\n\nID は誰でも読み取り、削除、偽造でき、拡縮や変換で失われることがあります。個人情報は入力しないでください。著作権の証明や AI 学習の防止はできません。\n\n次の声明を PNG に追加しますか？",
            "Save this page as a new transparent PNG without helper layers. Only fully opaque pixels may change, by one blue level at most.\n\nAnyone can read, remove or copy the ID. Resizing or conversion may erase it. Avoid personal data. The ID cannot prove ownership. A notice cannot prevent AI training.\n\nInclude this text notice in the PNG?"
        );
        let notice = match msg(
            h,
            &format!("{note}\n\n{NO_TRAINING_NOTICE}"),
            MB_YESNOCANCEL | MB_DEFBUTTON2 | MB_ICONINFORMATION,
        ) {
            IDYES => true,
            IDNO => false,
            _ => return Ok(()),
        };
        let Some(id) = prompt(
            h,
            l,
            l.text(
                "公開作者 ID（1–32 個英數字、- 或 _）",
                "公開作者 ID（半角英数字、-、_ の 1～32 文字）",
                "Public author ID (1–32 letters A–Z, a–z, digits, - or _)",
            ),
            "",
        ) else {
            return Ok(());
        };
        if !valid_author_id(&id) {
            return Err(explain(l, PublicPngError::InvalidId));
        }
        let Some(path) = pick_file(h, false, "PNG\0*.png\0", "png", "public.png", false) else {
            return Ok(());
        };
        if self.copy_name_reserved(&path) {
            return Err(explain(l, PublicPngError::InvalidPath));
        }
        self.work
            .doc()
            .save_public_png(&path, &id, notice)
            .map_err(|e| explain(l, e))?;
        self.status = format!(
            "{}  ·  {}",
            l.text(
                "已匯出展示副本",
                "公開用コピーを書き出しました",
                "Exported public copy"
            ),
            path.display()
        );
        Ok(())
    }

    pub(super) unsafe fn read_public_png(&mut self, h: HWND) -> Result<(), String> {
        let l = self.work.lang();
        if self.public_read.is_some() {
            return Err(l
                .text(
                    "正在讀取署名，按 Esc 取消。",
                    "署名を読み取り中です。Esc で中止できます。",
                    "Reading an ID. Press Esc to cancel.",
                )
                .into());
        }
        let Some(path) = pick_file(
            h,
            true,
            "PNG / JPEG\0*.png;*.jpg;*.jpeg;*.jpe\0",
            "png",
            "",
            false,
        ) else {
            return Ok(());
        };
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let cancel = Arc::new(AtomicBool::new(false));
        let token = cancel.clone();
        let handle = thread::Builder::new()
            .name("irism-read-id".into())
            .spawn(move || Report::read(&path, &token))
            .map_err(|e| e.to_string())?;
        self.public_read = Some(ReadJob {
            name,
            cancel,
            handle,
        });
        self.status = l
            .text(
                "正在讀取署名，按 Esc 取消。",
                "署名を読み取り中です。Esc で中止できます。",
                "Reading an ID. Press Esc to cancel.",
            )
            .into();
        Ok(())
    }

    pub(super) fn cancel_public_read(&mut self) {
        if let Some(job) = &self.public_read {
            job.cancel.store(true, Ordering::Relaxed);
            self.status = self
                .work
                .lang()
                .text(
                    "已取消讀取署名",
                    "署名の読み取りを中止しました",
                    "ID check cancelled",
                )
                .into();
        }
    }

    pub(super) unsafe fn poll_public_read(&mut self, h: HWND) -> bool {
        let Some(job) = &self.public_read else {
            return false;
        };
        if !job.handle.is_finished() {
            return false;
        }
        if job.cancel.load(Ordering::Relaxed) {
            self.public_read = None;
            return true;
        }
        if self.drag != Drag::Idle || self.work.busy() || self.coach.is_some() || IsIconic(h) != 0 {
            return false;
        }
        let job = self.public_read.take().unwrap();
        let l = self.work.lang();
        let (text, warn) = match job
            .handle
            .join()
            .unwrap_or(Err(PublicPngError::Unsupported))
        {
            Ok(report) => report.describe(l),
            Err(PublicPngError::Unsupported) => (
                l.text(
                    "無法讀取，請選擇完整的 PNG 或 JPEG 圖片。",
                    "読み取れません。破損のない PNG または JPEG 画像を選択してください。",
                    "Could not read the image. Choose an intact PNG or JPEG file.",
                )
                .into(),
                true,
            ),
            Err(e) => (explain(l, e), true),
        };
        self.status = l
            .text(
                "署名檢查結束",
                "署名の確認が終了しました",
                "ID check finished",
            )
            .into();
        msg(
            h,
            &format!("{}\n\n{text}", job.name),
            if warn {
                MB_ICONWARNING
            } else {
                MB_ICONINFORMATION
            },
        );
        true
    }
}

#[test]
fn different_public_ids_are_shown_together_with_a_warning() {
    let mut report = Report {
        png: Some(PublicPngInfo {
            author_id: Some("Artist_1".into()),
            no_training_notice: true,
        }),
        enhanced: Some(Some("Artist_2".into())),
    };
    for l in [Lang::Zh, Lang::Ja, Lang::En] {
        let (text, warning) = report.describe(l);
        assert!(warning && text.contains("Artist_1") && text.contains("Artist_2"));
        assert!(text.contains(NO_TRAINING_NOTICE));
    }
    report.png = None;
    let (text, warning) = report.describe(Lang::En);
    assert!(!warning && text.contains("Artist_2") && !text.contains(NO_TRAINING_NOTICE));
}
