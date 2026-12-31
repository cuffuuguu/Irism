use super::*;

pub(super) fn title(l: Lang) -> &'static str {
    tr(
        l,
        [
            "你希望如何操作畫布？",
            "你希望如何操作画布？",
            "使い慣れた操作を選びましょう",
            "How do you like to work?",
            "어떤 방식으로 작업할까요?",
        ],
    )
}

pub(super) fn prompt(l: Lang, a: Action) -> &'static str {
    use Action::*;
    tr(
        l,
        match a {
            Pan => [
                "你希望如何平移畫布？",
                "你希望如何平移画布？",
                "キャンバスをどう移動しますか？",
                "How would you like to pan?",
                "캔버스를 어떻게 이동할까요?",
            ],
            Zoom => [
                "你希望如何縮放畫布？",
                "你希望如何缩放画布？",
                "キャンバスをどう拡大・縮小しますか？",
                "How would you like to zoom?",
                "어떻게 확대하거나 축소할까요?",
            ],
            Rotate => [
                "你希望如何旋轉畫布？",
                "你希望如何旋转画布？",
                "キャンバスをどう回転しますか？",
                "How would you like to rotate the view?",
                "캔버스를 어떻게 회전할까요?",
            ],
            Undo => [
                "你希望如何復原上一步？",
                "你希望如何撤销上一步？",
                "どの操作で取り消しますか？",
                "How would you like to undo?",
                "어떻게 실행을 취소할까요?",
            ],
            Redo => [
                "你希望如何重做？",
                "你希望如何重做？",
                "どの操作でやり直しますか？",
                "How would you like to redo?",
                "어떻게 다시 실행할까요?",
            ],
            Pick => [
                "你希望如何吸色？",
                "你希望如何吸色？",
                "どの操作で色を拾いますか？",
                "How would you like to pick a colour?",
                "색상을 어떻게 추출할까요?",
            ],
            Erase => [
                "你希望如何使用橡皮擦？",
                "你希望如何使用橡皮擦？",
                "消しゴムにどう切り替えますか？",
                "How would you like to erase?",
                "지우개를 어떻게 사용할까요?",
            ],
        },
    )
}

pub(super) fn hint(
    l: Lang,
    a: Action,
    t: Option<&Trigger>,
    waiting: bool,
    active: bool,
) -> &'static str {
    use Action::*;
    if waiting {
        return tr(
            l,
            [
                "按下快捷鍵，或在圖上按筆鍵、滑鼠鍵或滾動滾輪。",
                "按下快捷键，或在图上按笔键、鼠标键或滚动滚轮。",
                "割り当てたいキーを押してください。\r\nペンのサイドボタンやマウスは、下の絵の上で操作します。",
                "Press a shortcut or use a pen button, mouse button or wheel over the picture.",
                "단축키를 누르거나 그림 위에서 펜 버튼, 마우스 버튼 또는 휠을 사용하세요.",
            ],
        );
    }
    let Some(t) = t else {
        return tr(
            l,
            [
                "選擇組合，或按「自行按鍵」。",
                "选择组合，或点击“自行按键”。",
                "候補から選ぶか、［直接入力］を押してください。",
                "Choose a shortcut or select Record.",
                "단축키를 선택하거나 ‘직접 입력’을 누르세요.",
            ],
        );
    };
    if let Trigger::Pointer(c) = t
        && c.key.wheel()
    {
        return tr(
            l,
            [
                "在下圖滾動試試。筆與滑鼠可能共用滾輪訊號。",
                "在下图滚动试试。笔与鼠标可能共用滚轮信号。",
                "下の絵の上でホイールを回します。\r\nペンとマウスが同じ入力として認識される場合があります。",
                "Scroll over the picture. A pen and mouse may share wheel events.",
                "그림 위에서 스크롤하세요. 펜과 마우스가 같은 휠 신호를 보낼 수 있어요.",
            ],
        );
    }
    if matches!(t, Trigger::Keyboard(_)) {
        if a == Zoom {
            return tr(
                l,
                [
                    "在圖上按此鍵放大。縮小沿用原快捷鍵。",
                    "在图上按此键放大。缩小沿用原快捷键。",
                    "このキーで拡大します。縮小のショートカットは変わりません。",
                    "Press to zoom in. Zoom out keeps its current shortcut.",
                    "이 키로 확대하세요. 축소 단축키는 그대로 유지됩니다.",
                ],
            );
        }
        if !active && !matches!(a, Undo | Redo) {
            return tr(
                l,
                [
                    "按鍵切換工具，再於下圖點選或拖曳。",
                    "按键切换工具，再在下图点击或拖动。",
                    "キーを押してツールを切り替え、下の絵で試してください。",
                    "Press the key to switch tools, then click or drag on the picture.",
                    "키로 도구를 전환한 후 그림을 클릭하거나 드래그하세요.",
                ],
            );
        }
    }
    tr(
        l,
        match a {
            Pan => [
                "在圖上按住拖曳，試著移動畫面。",
                "在图上按住拖动，试着移动画面。",
                "下の絵をドラッグして、表示位置を動かしてみましょう。",
                "Hold and drag to move the picture.",
                "그림을 누른 채 드래그해 이동하세요.",
            ],
            Zoom => [
                "按住向右拖曳放大，向左縮小。",
                "按住向右拖动放大，向左缩小。",
                "右にドラッグすると拡大、左にドラッグすると縮小します。",
                "Drag right to zoom in or left to zoom out.",
                "오른쪽으로 드래그하면 확대되고 왼쪽으로 드래그하면 축소됩니다.",
            ],
            Rotate => [
                "繞著圖的中心拖曳。",
                "绕着图的中心拖动。",
                "絵の中心を軸に、円を描くようにドラッグします。",
                "Drag around the centre of the picture.",
                "그림 중앙을 중심으로 드래그하세요.",
            ],
            Undo => [
                "試著用這個組合復原，讓前景消失。",
                "试着用这个组合撤销，让前景消失。",
                "取り消すと手前の山が消えます。",
                "Try the shortcut to undo the foreground hills.",
                "단축키를 사용해 앞쪽 언덕을 지워 보세요.",
            ],
            Redo => [
                "試著用這個組合重做，讓鳥兒出現。",
                "试着用这个组合重做，让飞鸟出现。",
                "やり直すと鳥が現れます。",
                "Try the shortcut to bring back the birds.",
                "단축키를 사용해 새를 다시 표시해 보세요.",
            ],
            Pick => [
                "點選顏色，查看圖中右下角的色樣。",
                "点击颜色，查看图中右下角的色样。",
                "下の絵から色を拾うと、右下の色見本に表示されます。",
                "Sample a colour and check the swatch at the bottom right.",
                "색상을 추출하고 오른쪽 아래의 색상 견본을 확인하세요.",
            ],
            Erase => [
                "在圖上試擦一筆。使用筆側鍵時，筆尖須接觸畫面。",
                "在图上试擦一笔。使用笔侧键时，笔尖须接触画面。",
                "下の絵を消してみましょう。\r\nペン先をタブレットに当てた状態で操作してください。",
                "Erase part of the picture. A pen tip must touch the surface.",
                "그림의 일부를 지워 보세요. 펜촉이 표면에 닿아야 합니다.",
            ],
        },
    )
}

pub(super) fn issue(l: Lang, i: Issue) -> String {
    use Issue::*;
    match i {
        InUse(a) => format!(
            "{} · {}",
            a.name(l),
            tr(
                l,
                [
                    "已使用此組合，請改用其他按鍵。",
                    "已使用此组合，请换一个按键。",
                    "すでに割り当てられています。別の組み合わせを選んでください。",
                    "Already in use. Choose another shortcut.",
                    "이미 사용 중입니다. 다른 단축키를 선택하세요."
                ]
            )
        ),
        Reserved => tr(
            l,
            [
                "已指派或保留，請改用其他按鍵。",
                "已分配或保留，请换一个按键。",
                "このキーは使用中か、システムで予約されています。別のキーを選んでください。",
                "Already assigned or reserved. Try another key.",
                "이미 지정되었거나 예약된 키입니다. 다른 키를 선택하세요.",
            ],
        )
        .into(),
        Driver => tr(
            l,
            [
                "已設為交給驅動或全部平移。請選其他組合。",
                "已设为交给驱动或全部平移。请选择其他组合。",
                "［ドライバーに任せる］か［移動のみ］が有効です。\r\n別の組み合わせを選んでください。",
                "Driver control or Pan all is active. Choose another input.",
                "드라이버 제어 또는 모두 이동이 켜져 있습니다. 다른 입력을 선택하세요.",
            ],
        )
        .into(),
        Wrong => tr(
            l,
            [
                "此組合不支援這個動作。請改用其他組合。",
                "此组合不支持这个动作。请换一个组合。",
                "この操作には割り当てられません。別の組み合わせを選んでください。",
                "This input cannot perform that action. Try another.",
                "이 작업에 사용할 수 없는 입력입니다. 다른 조합을 선택하세요.",
            ],
        )
        .into(),
        Full => tr(
            l,
            [
                "快捷鍵已滿，請先移除其他設定。",
                "快捷键已满，请先移除其他设置。",
                "登録数の上限に達しました。不要な割り当てを解除してください。",
                "Shortcut list is full. Remove a binding first.",
                "단축키 목록이 가득 찼습니다. 먼저 키를 삭제하세요.",
            ],
        )
        .into(),
        Replace(old) => {
            let name = match old {
                Binding::Native => tr(
                    l,
                    [
                        "右鍵選單或共用筆鍵",
                        "右键菜单或共用笔键",
                        "右クリックメニューまたはサイドボタン",
                        "Context menu or shared pen button",
                        "바로 가기 메뉴 또는 공용 펜 버튼",
                    ],
                ),
                Binding::Ignore => tr(l, ["忽略", "忽略", "無効", "Ignore", "무시"]),
                Binding::Quick => tr(
                    l,
                    [
                        "快速存取",
                        "快速访问",
                        "クイックアクセス",
                        "Quick access",
                        "빠른 액세스",
                    ],
                ),
                _ => ACTIONS
                    .into_iter()
                    .find(|a| a.button() == old)
                    .map_or("", |a| a.name(l)),
            };
            format!(
                "{name} · {}",
                tr(
                    l,
                    [
                        "此組合已有用途。要取代它嗎？",
                        "此组合已有用途。要替换它吗？",
                        "現在の割り当てを変更しますか？",
                        "Already assigned. Replace it?",
                        "이미 지정된 기능을 바꿀까요?"
                    ]
                )
            )
        }
    }
}
