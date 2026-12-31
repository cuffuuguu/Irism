//! Short follow-ups operate on the current rig, never on a new interpretation
//! of the original prompt. Failure in any clause rejects the whole operation.
use super::*;

fn light_delta(s: &Scene, text: &str) -> Option<Result<SceneEdit, EditIssue>> {
    let w = Words::new(text.to_lowercase());
    let has = |t: &str| phrase(&w, t).is_some();
    if has(
        "不變|不变|保持|保留|維持|维持|不要|不改|鎖|锁|keep|don't|without|lock|固定|保つ|그대로|유지|잠금",
    ) {
        return None;
    }
    let exposure = has(
        "亮一|更亮|亮點|亮点|再亮|加亮|打亮|提高亮度|強一|强一|強些|更強|更强|明るく|強く|brighter|brighten|stronger|밝게|강하게",
    );
    let dim = has(
        "暗一|暗點|暗点|再暗|更暗|壓暗|压暗|調暗|调暗|降低亮度|弱一|更弱|暗く|弱く|darker|dimmer|weaker|어둡게|약하게",
    );
    let warm = has("暖一|暖點|暖点|再暖|偏暖|更暖|暖かく|暖かみ|暖色に|warmer|따뜻하게");
    let cold = has("冷一|冷點|冷点|再冷|偏冷|更冷|冷たく|寒色に|cooler|colder|차갑게");
    let contrast = has("對比|对比|反差|コントラスト|contrast|대비");
    let up = contrast && has("高一|大一|更高|再高|拉大|加強|加强|提高|more|higher|上げ|높");
    let down = contrast && has("低一|小一|更低|再低|減少|减少|降低|less|lower|下げ|낮");
    if !(exposure || dim || warm || cold || up || down) {
        return None;
    }
    if has(
        "膚色|肤色|人物|衣服|袖|眼睛|face|skin|shirt|肌|피부|鏡頭|镜头|camera|カメラ|카메라|透視|透视|perspective",
    ) {
        return None;
    }
    if exposure && dim || warm && cold || up && down {
        return Some(Err(EditIssue::Ambiguous));
    }
    if s.locks.light {
        return Some(Err(EditIssue::Locked));
    }
    let n = if has("大幅|明顯|明显|很多|多一點|much|a lot|かなり|大きく|훨씬") {
        2.0
    } else if has("略微|稍微|一點點|一点点|slightly|ほんの少し|살짝") {
        0.5
    } else {
        1.
    };
    let mut light = s.light;
    if warm || cold {
        light.warmth = (light.warmth + if warm { 0.25 * n } else { -0.25 * n }).clamp(-1., 1.);
    }
    let power = if exposure || up {
        1.35_f32.powf(n)
    } else if dim || down {
        1.35_f32.powf(-n)
    } else {
        1.
    };
    let ambient = has("環境光|环境光|暗部|陰影|阴影|ambient|shadow|環境光|그림자");
    if !ambient || contrast {
        light.power = (light.power * power).clamp(0., 8.);
    }
    if !has("主光|主燈|主灯|key light|主光源|주광") || contrast {
        light.ambient = (light.ambient * if contrast { 1. / power } else { power }).clamp(0., 2.);
    }
    Some(if light == s.light {
        Err(EditIssue::NoChange)
    } else {
        Ok(SceneEdit::Light(light))
    })
}
fn guide_edit(scene: &Scene, text: &str) -> Option<Result<SceneEdit, EditIssue>> {
    let normalized = text.trim().to_lowercase();
    let edit = match normalized.as_str() {
        "顯示座面" | "显示座面" | "顯示坐姿接觸面" | "显示坐姿接触面" | "座面を表示" | "show seat guide" | "좌면 표시" => SceneEdit::SeatGuides(true),
        "隱藏座面" | "隐藏座面" | "不要座面" | "隱藏坐姿接觸面" | "隐藏坐姿接触面" | "座面を隠す" | "hide seat guide" | "좌면 숨기기" => SceneEdit::SeatGuides(false),
        "顯示地面格線" | "显示地面网格" | "顯示地板網格" | "床グリッドを表示" | "show floor grid" | "바닥 격자 표시" => SceneEdit::Grid(true),
        "隱藏地面格線" | "隐藏地面网格" | "隱藏地板網格" | "不要地面格線" | "床グリッドを隠す" | "hide floor grid" | "바닥 격자 숨기기" => SceneEdit::Grid(false),
        _ => return None,
    };
    Some(if scene.locks.objects { Err(EditIssue::Locked) } else { Ok(edit) })
}
fn clause(scene: &Scene, text: &str) -> Result<Vec<SceneEdit>, EditIssue> {
    if let Some(list) = signs::revision(scene,text){return list;}
    if let Some(edit) = guide_edit(scene, text) {
        return edit.map(|e| vec![e]);
    }
    let (rest,visibility)=visibility_request(text);
    if let Some(solo)=visibility {
        if solo && scene.figures.is_empty(){return Err(EditIssue::Figure);}
        let mut changes=if rest.is_empty(){vec![]}else{clause(scene,&rest)?};
        changes.push(SceneEdit::FiguresOnly(solo));
        return Ok(changes);
    }
    if let Some(result) = group_adjustments(scene, text) {
        return result;
    }
    if let Some(delta) = light_delta(scene, text) {
        return delta.map(|d| vec![d]);
    }
    let change = interpret_edit(scene, text)?;
    if !change.unsupported.is_empty() {
        return Err(EditIssue::Unsupported);
    }
    Ok(vec![change.edit])
}

pub fn interpret_revision(
    scene: &Scene,
    text: &str,
) -> Result<Vec<SceneEdit>, (String, EditIssue)> {
    if text.len() > 4096 || text.contains('\0') {
        return Err((String::new(), EditIssue::Parse(CompositionIssue::Length)));
    }
    if let Some(edit) = guide_edit(scene, text) {
        return edit.map(|e| vec![e]).map_err(|err| (text.into(), err));
    }
    let whole = Words::new(text.to_lowercase());
    // Keep preservation and negation scopes in the original conservative
    // parser instead of changing a protected item in a subsequent clause.
    if phrase(&whole,"保留|維持|维持|保持|不改|不動|不动|不變|不变|別動|别动|不要|鎖|锁|keep|without|don't|lock|fixed|unchanged|そのまま|固定|変えず|動かさず|유지|그대로|고정|잠금").is_some(){
        let d=interpret_edit(scene,text).map_err(|e|(text.into(),e))?;
        if !d.unsupported.is_empty(){return Err((d.unsupported.join(" · "),EditIssue::Unsupported));}
        return Ok(vec![d.edit]);
    }
    let split = text
        .replace(" and then ", ",")
        .replace(" then ", ",")
        .replace(" and ", ",")
        .replace("然後", ",")
        .replace("然后", ",")
        .replace("同時", ",")
        .replace("同时", ",")
        .replace("並且", ",")
        .replace("并且", ",")
        .replace("そして", ",")
        .replace("그리고", ",");
    let parts = split
        .split([',', '，', '、', '。', ';', '；', '\n'])
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>();
    if parts.len() > 10 || parts.is_empty() {
        return Err((String::new(), EditIssue::Unsupported));
    }
    if parts.len()>1 && let Ok(combined)=interpret_edit(scene,text)
        && matches!(combined.edit,SceneEdit::Camera(_)) && combined.unsupported.is_empty()
        && parts.iter().all(|part| matches!(clause(scene,part),Ok(items) if matches!(&items[..],[SceneEdit::Camera(_)]))){
        return Ok(vec![combined.edit]);
    }
    let mut preview = scene.clone();
    let mut edits = Vec::new();
    for part in parts {
        let delta = match clause(&preview, part) {
            Err(EditIssue::NoChange) => continue,
            Err(issue) => return Err((part.into(), issue)),
            Ok(delta) => delta,
        };
        for edit in delta {
            if preview.apply(edit) {
                edits.push(edit);
            }
        }
    }
    if preview == *scene || edits.is_empty() {
        Err((text.into(), EditIssue::NoChange))
    } else {
        Ok(edits)
    }
}
