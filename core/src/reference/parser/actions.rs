//! Compose hand intent from a verb and its object. Keep grip, side and
//! support constraints distinct from the body pose and the camera direction.
use super::*;

const HOLD:&str="拿|舉|举|握|持|端|架|抬起|攤開|攤著|捧|抓|holding|holds|hold|carrying|raising|aims|構え|持つ|持って|들고|겨누";
const AIM:&str="瞄準|瞄准|對準|对准|平舉|指向|槍口朝|枪口朝|抵肩|狙って|狙う|aiming|aims at|take aim|aim|pointed at|조준|겨누";
const SHOT:&str="射擊|射击|發射|開火|开火|擊發|撃つ|射撃|発砲|firing|fires|fire|shooting|shoots|사격|발사";
const GUN:&str="手槍|手枪|步槍|步枪|長槍|槍械|槍|枪|拳銃|銃|gun|rifle|handgun|pistol|firearm|총|권총|소총";
const AIM_IMPLIED:&str="開槍|开枪|拔槍|举枪|發砲|發炮|雙手瞄準|单手瞄准|單手瞄準|雙手射擊|單手射擊|take aim|takes aim|taking aim|firing stance|shooting stance|총을 쏘";
const SINGLE:&str="單手|单手|一隻手|一只手|單臂|單邊手|片手|one hand|one-handed|one handed|single-handed|한 손";
const TWO:&str="雙手|两手|雙臂|雙掌|兩手|双手|両手|both hands|two hands|two-handed|two handed|with both|양손|두 손";
const LEFT:&str="左手|左臂|left hand|left-handed|left handed|왼손";
const RIGHT:&str="右手|右臂|right hand|right-handed|right handed|오른손";

/// Distinct actor clauses must not lend one another verbs or props.
fn related(t:&Words,verbs:&str,objects:&str)->bool {
    let mut found=false;
    let occurrences=|aliases:&str|->Vec<(usize,usize)> {
        aliases.split('|').flat_map(|s|t.match_indices(s).filter_map(move |(i,_)|boundary(t,i,s).then_some((i,i+s.len())))).collect()
    };
    let nouns=occurrences(objects);
    if nouns.is_empty(){return false;}
    for (a,b) in occurrences(verbs) {
        for &(c,d) in &nouns{
            let between=if b<=c {&t[b..c]} else if d<=a{&t[d..a]}else{""};
            if between.len()>49 ||between.contains(['，',',','。',';','；','、','！','?','？','\n']) ||
              ["沒有","不要","沒有要","不是","別","not ","without ","左邊","右邊","前排","後排","第一位","另一位","另一人"].iter().any(|s|between.contains(s)){continue;}
            t.note(a,b-a);t.note(c,d-c);found=true;
        }
    }
    found
}
fn aiming(t:&Words)->bool {
    // Stage and sports metaphors without the matching held object do not
    // assign a prop. Phrases such as 'shooting a portrait' stay photographic.
    if ["射擊遊戲","射击游戏","射擊場景圖示","shooting game","shooting a portrait","water gun fight"].iter().any(|s|t.contains(s)){return false;}
    let evident=phrase(t,AIM_IMPLIED).is_some();
    let held=related(t,HOLD,GUN);
    let aligned=related(t,AIM,GUN);
    let released=related(t,SHOT,GUN);
    if !(evident||held||aligned||released){return false;}
    phrase(t,AIM);
    phrase(t,SHOT);
    phrase(t,GUN);
    phrase(t,"著|着|向前方|朝前方|向前|朝前|向著前方|看向前方|準備|準備好|擺出|姿勢|姿势|瞄向|the|a|an|at|straight ahead|pointing forward|holding|with|and|pose|姿勢|ポーズ|を|하는|자세");
    true
}

pub(super) fn profile(t:&Words)->Result<Option<ReachGrip>,CompositionIssue>{
    if !aiming(t){return Ok(None);}
    let left=one(t,&[(true,LEFT),(false,RIGHT)],CompositionIssue::Gesture)?;
    let paired=one(t,&[(true,TWO),(false,SINGLE)],CompositionIssue::Gesture)?;
    Ok(Some(ReachGrip{left:left.unwrap_or(false),paired:paired.unwrap_or(left.is_none())}))
}
pub(super) fn gestures(t:&Words,g:&mut Vec<Gesture3>){
    let aim=aiming(t);
    if aim {for key in [LEFT,RIGHT,TWO,SINGLE]{phrase(t,key);}}
    let held=[
       (Gesture3::Point,aim),
       (Gesture3::Read,related(t,"拿|攤|持|翻|看|閱讀|讀|捧|握|翻開|讀著|讀着|read|reading|holding|studying|flipping|paging|眺め|持って|読ん|읽는|펼친","漫畫|杂志|雜誌|小說|小説|漫畫書|筆記本|畫冊|樂譜|文件夾|教科書|繪本|報紙|相簿|日記本|書籍|書本|书本|comic|manga|magazine|novel|newspaper|notebook|album|本を|雑誌|책|신문")),
       (Gesture3::Cup,related(t,HOLD,"馬克杯|马克杯|水杯|茶杯|杯子|咖啡杯|杯|熱飲|熱茶|熱湯|mug|cup|コップ|カップ|잔|머그")),
       (Gesture3::Umbrella,related(t,HOLD,"雨傘|傘|伞|umbrella|parasol|우산")),
    ];
    for (m,matched) in held {
        if matched&&!g.contains(&m){g.push(m);}
    }
}

/// Negation is applied to an action, not the rest of the sentence.
pub(super) fn exclusions(t:&mut String,out:&mut Vec<String>){
    let mut from=0;
    let mut ranges=Vec::new();
    for part in t.split_inclusive(['，',',','。',';','；','、','！','?','？','\n']){
        if let Some((start,_))=["不要","別","不想","不准","不要有","避免","without ","do not ","no "].into_iter().filter_map(|p|part.find(p).map(|a|(a,p))).min_by_key(|x|x.0)
            && !part[..start].ends_with('要') {
            let phrase=Words::new(part[start..].to_string());
            if aiming(&phrase) {
                let marks=phrase.marked.borrow();
                if let Some(last)=marks.iter().rposition(|v|*v){
                    ranges.push((from+start,from+start+last+1));
                }
            }
        }
        from+=part.len();
    }
    for (a,b) in ranges.into_iter().rev(){out.push(t[a..b].into());t.replace_range(a..b," ");}
}
