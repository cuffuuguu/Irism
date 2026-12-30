//! The toolbar and detailed garment editor share the same portable
//! pattern reader. Coordinates, poses, light and camera never enter a preset.
use super::*;

// Use the same piece choices as the garment editor. A change touches only
// the chosen slot. Imported patterns remain available through the file picker.
const PIECES: [(&str, bool, usize, [&str; 5]); 6] = [
    (
        "tee",
        true,
        1,
        ["T 恤", "T 恤", "Tシャツ", "T-shirt", "티셔츠"],
    ),
    (
        "shirt",
        true,
        2,
        ["襯衫", "衬衫", "シャツ", "Shirt", "셔츠"],
    ),
    (
        "skirt",
        false,
        1,
        ["長裙", "长裙", "ロングスカート", "Long skirt", "긴 치마"],
    ),
    (
        "short_skirt",
        false,
        2,
        ["短裙", "短裙", "ミニスカート", "Short skirt", "짧은 치마"],
    ),
    (
        "trousers",
        false,
        3,
        ["長褲", "长裤", "ロングパンツ", "Trousers", "긴 바지"],
    ),
    (
        "shorts",
        false,
        4,
        ["短褲", "短裤", "ショートパンツ", "Shorts", "반바지"],
    ),
];
fn label(l: Lang, s: [&'static str; 5]) -> &'static str {
    s[match l {
        Lang::Zh => 0,
        Lang::ZhHans => 1,
        Lang::Ja => 2,
        Lang::En => 3,
        Lang::Ko => 4,
    }]
}

impl App {
    pub(crate) unsafe fn quick_outfit(&mut self, h: HWND, id: u32) -> Result<(), String> {
        let l = self.work.lang();
        let mut anchor = POINT::default();
        GetCursorPos(&mut anchor);
        ScreenToClient(h, &mut anchor);
        let mut all = false;
        loop {
            let d = self.work.doc();
            let Some(scene) = d.scene(id) else {
                return Ok(());
            };
            if scene.figures.is_empty() {
                return Err(l
                    .text(
                        "場景中沒有可換裝的人物。",
                        "人物がいません。",
                        "Add a figure first.",
                    )
                    .into());
            }
            let n = scene.figures.len();
            let i = self.observer.figure.min(n - 1);
            let active = scene.figures[i].garment;
            let enabled = !scene.locks.pose && d.find(id).is_some_and(|row| d.editable(row));
            let mut menu = Menu::new("clothes", l.text("衣著", "衣装", "Clothes"));
            if n > 1 {
                for j in 0..n {
                    menu.mark(
                        &format!("actor{j}"),
                        &format!("{}  {}", l.text("人物", "人物", "Figure"), j + 1),
                        !all && j == i,
                    );
                }
                menu.mark(
                    "all",
                    label(
                        l,
                        [
                            "套用到所有人物",
                            "应用到所有人物",
                            "全員に適用",
                            "Apply to all figures",
                            "모든 인물에 적용",
                        ],
                    ),
                    all,
                );
            }
            for (j, (key, upper, index, title)) in PIECES.into_iter().enumerate() {
                let choice = pattern_ui::choose(active, upper, index);
                let item = menu.mark(key, label(l, title), !all && choice == Some(active));
                item.divider = (n > 1 && j == 0) || j == 2;
                item.enabled = enabled && (all || choice.is_some());
            }
            menu.add(
                "edit",
                label(
                    l,
                    [
                        "版型、長度與布料…",
                        "版型、长度与布料…",
                        "型紙・丈・生地の調整…",
                        "Cut, length and fabric…",
                        "패턴, 길이 및 원단…",
                    ],
                ),
            )
            .divider = true;
            menu.add(
                "import",
                label(
                    l,
                    [
                        "匯入衣著或布料…",
                        "导入衣着或布料…",
                        "衣装・生地を読み込む…",
                        "Import clothing or fabric…",
                        "의상 또는 원단 가져오기…",
                    ],
                ),
            )
            .enabled = enabled;
            menu.add("off", l.text("移除衣著", "衣装を外す", "Remove outfit"))
                .enabled = enabled;
            let Some(item) = dialogs::popup(h, &menu, Some(anchor)) else {
                return Ok(());
            };
            let key = item.key.as_str();
            if let Some(index) = key
                .strip_prefix("actor")
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|j| *j < n)
            {
                self.observer.figure = index;
                all = false;
                continue;
            }
            if key == "all" {
                all = !all;
                continue;
            }
            if key == "edit" {
                self.observer.choose(d, id);
                self.observer.tab = Tab::Clothes;
                self.observer.figure = i;
                self.observer.compact = false;
                return self.observer.start(self.hwnd, l, self.painter());
            }
            if !enabled {
                return Ok(());
            }
            let path = if key == "import" {
                let Some(path) =
                    dialogs::choose_file(h, true, "Irism Outfit (*.json)\0*.json\0", "json", "")
                else {
                    return Ok(());
                };
                Some(path)
            } else {
                None
            };
            let mut edits = Vec::new();
            for (j, fig) in scene.figures.iter().enumerate() {
                if !all && i != j {
                    continue;
                }
                let g = fig.garment;
                let new = if let Some(path) = &path {
                    pattern_ui::read_on(path, l, g)?
                } else if key == "off" {
                    Garment::default()
                } else if let Some(&(_, upper, index, _)) = PIECES.iter().find(|p| p.0 == key) {
                    let Some(selected) = pattern_ui::choose(g, upper, index) else {
                        continue;
                    };
                    selected
                } else {
                    return Ok(());
                };
                if new != g {
                    edits.push(SceneEdit::Garment(j, new));
                }
            }
            if edits.is_empty() {
                return Ok(());
            }
            if let Some(frame) = d.prepare_scene_edits(id, &edits, Quality::Fine)
                && self.work.e.commit_scene(frame)
            {
                self.work.helpers = true;
                self.status = format!("{}  × {}", item.title, edits.len());
                return Ok(());
            }
            return Err(l
                .text(
                    "換裝未完成。請檢查圖層與人物鎖定。",
                    "衣装の変更に失敗しました。レイヤーと人物のロックを確認してください。",
                    "Check the layer and figure locks.",
                )
                .into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quick_pieces_keep_the_other_slot_and_manual_fabric() {
        let mut g = Garment::default();
        g.wind = 0.65;
        let mut combinations = Vec::new();
        for (_, _, top, _) in &PIECES[..2] {
            let shirt = pattern_ui::choose(g, true, *top).unwrap();
            for (_, _, bottom, _) in &PIECES[2..] {
                let outfit = pattern_ui::choose(shirt, false, *bottom).unwrap();
                assert_eq!(outfit.pieces().0, shirt.pieces().0);
                assert_eq!(outfit.wind, g.wind);
                assert_eq!(outfit.pleats, 0);
                assert!(outfit.to_json().is_ok());
                assert!(!combinations.contains(&outfit));
                combinations.push(outfit);
            }
        }
        assert_eq!(combinations.len(), 8);
    }
}
