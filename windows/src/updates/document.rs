//! A checked future document envelope may offer one release download.
//! Only the UI sees the format number. No document, path, or format is
//! passed to the release workers, and the saved update preference is untouched.
use super::*;

const RELEASES: &str = "https://github.com/cuffuuguu/Irism/releases";

pub(crate) fn notice(l: Lang, error: &std::io::Error) -> Option<String> {
    let version = irism_core::newer_irsp_version(error)?;
    let text = tr(
        l,
        [
            "這份畫稿使用較新的格式，目前的 Irism 無法開啟。原檔未變更。",
            "这份画稿使用较新的格式，当前的 Irism 无法打开。原文件未更改。",
            "この作品は新しい形式で保存されているため、現在の Irism では開けません。元のファイルは変更されていません。",
            "This project uses a newer format that your version of Irism cannot open. The file is unchanged.",
            "더 새로운 형식으로 저장된 작품이라 현재 Irism에서 열 수 없습니다. 원본 파일은 변경되지 않았습니다.",
        ],
    );
    Some(format!("IRSP{version}   ·   {text}"))
}

pub(super) fn checking(l: Lang) -> &'static str {
    tr(
        l,
        [
            "正在檢查 GitHub，找到正式新版後將在背景下載。",
            "正在检查 GitHub，找到正式新版后将在后台下载。",
            "GitHub で更新を確認中です。新しい正式版があればバックグラウンドでダウンロードします。",
            "Checking GitHub. A newer stable release will download in the background if available.",
            "GitHub에서 업데이트를 확인 중입니다. 새 정식 버전이 있으면 백그라운드에서 다운로드합니다.",
        ],
    )
}

pub(super) fn no_release(l: Lang) -> &'static str {
    tr(
        l,
        [
            "目前沒有可更新的正式版。請稍後再試，或請作者提供相容副本。",
            "目前没有可更新的正式版。请稍后再试，或请作者提供兼容副本。",
            "新しい正式版はまだありません。後でもう一度試すか、作成者に対応形式での保存を依頼してください。",
            "No newer stable release is available. Try later or ask the creator for a compatible copy.",
            "새 정식 버전이 없습니다. 나중에 다시 시도하거나 작성자에게 호환되는 사본을 요청하세요.",
        ],
    )
}

pub(super) fn cancelled(l: Lang) -> &'static str {
    tr(
        l,
        [
            "已略過本次更新，保留目前版本。",
            "已跳过本次更新，保留当前版本。",
            "今回の更新を見送りました。現在のバージョンを引き続き使用できます。",
            "Update skipped for now. Your current version is unchanged.",
            "이번 업데이트를 건너뛰었습니다. 현재 버전이 유지됩니다.",
        ],
    )
}

fn manual(l: Lang) -> String {
    let note = tr(
        l,
        [
            "此版本無法自動安裝更新（包括 RC 與獨立版）。請到 Irism 官方 GitHub 發行頁確認支援此格式的版本。",
            "此版本无法自动安装更新（包括 RC 和独立版）。请前往 Irism 官方 GitHub 发布页查看支持此格式的版本。",
            "この環境では自動更新を利用できません（RC 版・独立版など）。Irism 公式 GitHub のリリースページで対応するバージョンをご確認ください。",
            "Automatic installation is unavailable in this build, including RC and independent copies. Check the official Irism GitHub releases for a version that supports this format.",
            "RC 버전이나 독립 실행 버전 등에서는 자동 설치를 사용할 수 없습니다. Irism 공식 GitHub 릴리스에서 이 형식을 지원하는 버전을 확인하세요.",
        ],
    );
    format!("{note}\n{RELEASES}")
}

fn reopen(l: Lang) -> &'static str {
    tr(
        l,
        [
            "下載並驗證後，只有正常結束 Irism 才會安裝。請先儲存工作，再重新啟動並開啟原檔。最新正式版未必支援此格式。",
            "下载并验证后，仅在正常退出 Irism 时安装。请先保存工作，再重启并打开原文件。最新正式版不一定支持此格式。",
            "ダウンロードと検証が完了した後、Irism を通常どおり終了すると更新が適用されます。作業を保存し、再起動後に作品を開き直してください。最新の正式版でもこの形式に対応していない場合があります。",
            "After download and verification, installation waits for a normal exit. Save your work, restart Irism and reopen the file. Even the latest stable release may not support this format.",
            "다운로드와 검증이 끝나면 Irism을 정상 종료할 때 설치됩니다. 작업을 저장하고 다시 시작한 후 파일을 열어 보세요. 최신 정식 버전에서도 이 형식이 지원되지 않을 수 있습니다.",
        ],
    )
}

fn consent(l: Lang) -> String {
    let question = tr(
        l,
        [
            "要立即檢查 Irism 官方 GitHub，並在有正式新版時自動於背景下載嗎？",
            "要立即检查 Irism 官方 GitHub，并在有正式新版时自动在后台下载吗？",
            "Irism 公式 GitHub で更新を確認し、新しい正式版があれば今すぐバックグラウンドでダウンロードしますか？",
            "Check the official Irism GitHub releases now and download a newer stable version in the background if available?",
            "지금 Irism 공식 GitHub에서 업데이트를 확인하고 새 정식 버전이 있으면 백그라운드에서 다운로드할까요?",
        ],
    );
    let privacy = tr(
        l,
        [
            "僅限本次，不會更改自動更新設定，也不會傳送畫稿內容或檔名。可在「說明」選單取消。",
            "仅限本次，不会更改自动更新设置，也不会发送画稿内容或文件名。可在“帮助”菜单取消。",
            "今回のみの確認です。自動更新の設定は変わりません。作品の内容やファイル名は送信されません。［ヘルプ］メニューから取り消せます。",
            "This is a one-time request. No file name or contents are sent. Automatic update settings stay unchanged. Cancel from Help.",
            "이번에만 적용하며 자동 업데이트 설정은 변경하지 않습니다. 파일 이름이나 내용은 전송하지 않습니다. 도움말 메뉴에서 취소할 수 있습니다.",
        ],
    );
    format!("{question}\n\n{privacy}\n\n{}", reopen(l))
}

impl Updater {
    /// The callback shows either a yes/no question or a read-only notice.
    /// Its result can start work only in the question branch.
    pub(crate) fn document_update(
        &mut self,
        l: Lang,
        error: &std::io::Error,
        show: impl FnOnce(&str, bool) -> bool,
    ) -> Option<String> {
        let header = notice(l, error)?;
        if !self.active {
            show(&format!("{header}\n\n{}", manual(l)), false);
            return Some(header);
        }
        let checking = matches!(self.state, State::CheckingOnce { .. })
            || self.state == State::Checking && self.mode == UpdateMode::Install;
        if checking || matches!(self.state, State::Downloading(_) | State::Queued(_)) {
            let status = if checking {
                self::checking(l).into()
            } else {
                self.status(l)
            };
            show(&format!("{header}\n\n{status}\n\n{}", reopen(l)), false);
            return Some(status);
        }
        if !show(&format!("{header}\n\n{}", consent(l)), true) {
            return Some(cancelled(l).into());
        }
        if matches!(self.state, State::Found(_)) && self.candidate.is_some() {
            // Reuse the result of an already verified stable release lookup.
            self.prepare();
        } else {
            let joined = self.state == State::Checking && self.job.is_some();
            if !joined {
                self.check();
            }
            if self.state == State::Checking {
                self.state = State::CheckingOnce { joined };
            }
        }
        Some(self.status(l))
    }
}
