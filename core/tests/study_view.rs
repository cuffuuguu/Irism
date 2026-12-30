use irism_core::{Engine,reference::*};

#[test]
fn language_keeps_context_without_constructing_a_set() {
    for (prompt, count) in [
        ("兩個人坐在車子前座，鏡頭從後方拍", 2),
        ("三個人在街角擺出不同的姿勢", 3),
        ("特寫，一個人孤獨地看著月光", 1),
        ("一個人在街上散步，鏡頭很低", 1),
    ] {
        let mut scenes = compose_scenes(prompt).unwrap();
        scenes.extend(explore_scene(prompt, 41).unwrap().scenes);
        assert!(!scenes.is_empty());
        for s in scenes {
            assert!(s.valid() && s.props.is_empty(), "{prompt}");
            assert_eq!(s.figures.len(), count, "{prompt}");
            if count == 2 {
                assert!(s.figures.iter().all(|f| f.pose == Pose::Sit));
                assert!(s.camera.eye().z < s.camera.focus.z);
            }
        }
    }
}

#[test]
fn hand_edits_leave_manual_and_saved_objects_in_place() {
    let mut s = Scene::default();
    assert!(s.apply(SceneEdit::Arms(0, Gesture3::Cup)));
    assert!(s.props.is_empty());
    s.props.push(Prop::handheld(&s.figures[0]).unwrap());
    let mut s: Scene = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert!(s.apply(SceneEdit::AddProp(PropKind::Box)));
    let original = s.props.clone();
    for gesture in [Gesture3::Read, Gesture3::Relax, Gesture3::Umbrella] {
        assert!(s.apply(SceneEdit::Arms(0, gesture)));
        assert_eq!(s.props, original);
    }
    assert!(s.apply(SceneEdit::Reach(0, ReachGrip { left: false, paired: true })));
    assert_eq!(s.props, original);
}
#[test]
fn new_studies_are_isolated_but_reversible(){
 for text in ["兩個學生放學時走在一起","雨夜，一個人坐在候車亭，雙手捧杯","一個人坐下","一個站立的人"] {
    let mut s=interpret_scene(text).unwrap().scenes.remove(0);
    assert!(s.props.is_empty(), "{text}");
    let mut original=s.clone();original.figures_only=false;
    s.begin_character_study();
    assert!(s.figures_only,"{text}");
    let mut e=Engine::new(1680,280,1).unwrap();
    let id=e.add_scene("Study",s.clone(),180).unwrap();
    let rgba=e.doc().layer_rgba(e.doc().find(id).unwrap()).unwrap();
    assert!(rgba.chunks_exact(4).any(|px|px[3]==0));
    assert!(rgba.chunks_exact(4).any(|px|px[3]==255));
    let saved:Scene=serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
    assert_eq!(saved,s);
    let edits=interpret_revision(&s,"顯示場景").unwrap();
    let change=e.doc().prepare_scene_edits(id,&edits,Quality::Fine).unwrap();
    assert!(e.commit_scene(change));assert_eq!(e.doc().scene(id),Some(&original));
    assert!(e.undo());assert_eq!(e.doc().scene(id),Some(&s));
 }
}
#[test]
fn explicit_visibility_is_respected(){
 for (text,solo) in [("一個人坐著，只要人偶",true),("兩個學生放學時走在一起，顯示場景",false),("one person sitting, figures only",true),("一人で立つ、人物だけ",true)]{
    let mut s=interpret_scene(text).unwrap().scenes.remove(0);
    s.begin_character_study();
    assert_eq!(s.figures_only,solo,"{text}");
 }
}
