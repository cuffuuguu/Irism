use super::*;
use VectorEdit::*;

fn line(a: [f32; 2], b: [f32; 2]) -> VectorEdit {
    Add(VectorPath {
        color: [19, 63, 124, 255],
        nodes: vec![
            VectorNode {
                point: a,
                width: 2.,
            },
            VectorNode {
                point: b,
                width: 6.,
            },
        ],
    })
}
fn drawing(e: &Engine) -> &VectorDrawing {
    e.doc().vector(e.doc().active()).unwrap()
}

#[test]
fn crossing_edit_undo_save_reopen_and_keep_editing() {
    let mut e = Engine::new(100, 100, 1).unwrap();
    assert!(e.add_vector_layer("Ink"));
    let id = e.doc().current().id;
    assert!(e.edit_vector(id, line([10., 50.], [90., 50.])));
    assert!(e.edit_vector(id, line([50., 10.], [50., 90.])));
    let untouched = drawing(&e).paths[1].clone();
    let near = drawing(&e).nearest_segment([30., 50.], 2.).unwrap();
    assert!(e.edit_vector(id, Insert(near)));
    assert_eq!(drawing(&e).paths[0].nodes[1], VectorNode::new(30., 50., 3.));
    assert!(e.edit_vector(id, Move(0, 1, [30., 30.])));
    assert_eq!(e.doc().pixel(e.doc().active(), 30, 30)[3], 255);
    assert!(e.edit_vector(id, Width(0, 1, 14.)));
    assert_eq!(e.doc().pixel(e.doc().active(), 30, 35)[3], 255);
    assert!(e.edit_vector(id, Remove(0, 1)));
    let before = drawing(&e).clone();
    let hit = drawing(&e).nearest_segment([18., 50.], 2.).unwrap();
    assert!(e.edit_vector(id, Trim(hit)));
    assert_eq!(drawing(&e).paths[0].nodes[0], VectorNode::new(50., 50., 4.));
    assert_eq!(e.doc().pixel(e.doc().active(), 18, 50), [0; 4]);
    assert!(Arc::ptr_eq(&untouched, &drawing(&e).paths[1]));
    assert!(e.undo());
    assert_eq!(*drawing(&e), before);
    let mut reopened = Engine::decode(&e.doc().encode()).unwrap();
    assert_eq!(reopened.doc().current().kind, Kind::Vector);
    assert_eq!(*drawing(&reopened), before);
    assert!(reopened.edit_vector(id, Insert(near)));
    assert!(reopened.edit_vector(id, Width(0, 1, 9.)));
    assert!(reopened.edit_vector(id, Move(0, 1, [30., 50.5])));
    let again = Engine::decode(&reopened.doc().encode()).unwrap();
    assert_eq!(
        drawing(&again).paths[0].nodes[1],
        VectorNode::new(30., 50.5, 9.)
    );
    assert_eq!(drawing(&again).paths[1], untouched);
}

#[test]
fn intersecting_two_paths_splits_only_the_chosen_line() {
    let mut e = Engine::new(100, 100, 1).unwrap();
    assert!(e.add_vector_layer("A"));
    let id = e.doc().current().id;
    for (a, b) in [
        ([10., 50.], [90., 50.]),
        ([30., 20.], [30., 80.]),
        ([70., 20.], [70., 80.]),
    ] {
        assert!(e.edit_vector(id, line(a, b)));
    }
    let hit = drawing(&e).nearest_segment([50., 50.], 0.).unwrap();
    assert!(e.edit_vector(id, Trim(hit)));
    let paths = &drawing(&e).paths;
    assert_eq!(paths.len(), 4);
    assert_eq!(paths[0].nodes[1], VectorNode::new(30., 50., 3.));
    assert_eq!(paths[1].nodes[0], VectorNode::new(70., 50., 5.));
    assert_eq!(e.doc().pixel(e.doc().active(), 50, 50)[3], 0);
    assert!(e.undo());
    assert!(e.redo());
    assert_eq!(drawing(&e).paths.len(), 4);
}

#[test]
fn reject_invalid_changes_and_preserve_locks_and_transforms() {
    let mut e = Engine::new(100, 100, 1).unwrap();
    let old = e.doc().encode();
    assert!(Engine::decode(&old).unwrap().doc().vector(0).is_none());
    assert!(e.add_vector_layer("A"));
    let id = e.doc().current().id;
    assert!(e.edit_vector(id, line([8., 8.], [42., 25.])));
    let version = e.doc().version();
    for edit in [
        Width(0, 1, f32::NAN),
        Move(0, 1, [f32::INFINITY, 0.]),
        Remove(0, 0),
        Remove(1, 3),
        Delete(1),
    ] {
        assert!(!e.edit_vector(id, edit));
    }
    assert!(!e.edit_vector(id + 1, Delete(0)));
    assert_eq!(e.doc().version(), version);
    assert!(e.lock(true));
    assert!(!e.edit_vector(id, Delete(0)));
    assert!(e.lock(false));
    assert!(e.transform(Transform::translate(2., 3.), false));
    assert_eq!(drawing(&e).paths[0].nodes[0], VectorNode::new(10., 11., 2.));
    assert!(e.edit_vector(id, Rasterize));
    assert_eq!(e.doc().current().kind, Kind::Paint);
    assert!(e.undo());
    assert_eq!(drawing(&e).paths.len(), 1);
}

#[test]
fn translucent_joins_and_resized_nodes_match_their_cache() {
    let mut e = Engine::new(64, 64, 1).unwrap();
    assert!(e.add_vector_layer("A"));
    let id = e.doc().current().id;
    assert!(e.edit_vector(
        id,
        Add(VectorPath {
            color: [30, 40, 50, 127],
            nodes: vec![
                VectorNode::new(10., 30., 6.),
                VectorNode::new(30., 30., 6.),
                VectorNode::new(35., 46., 6.)
            ]
        })
    ));
    assert_eq!(e.doc().pixel(e.doc().active(), 30, 30), [30, 40, 50, 127]);
    assert!(e.resample(128, 128, false));
    assert_eq!(
        drawing(&e).paths[0].nodes[1],
        VectorNode::new(60., 60., 12.)
    );
    assert_eq!(e.doc().pixel(e.doc().active(), 60, 60), [30, 40, 50, 127]);
    assert!(e.edit_vector(id, Move(0, 1, [90., 20.])));
    assert_eq!(e.doc().pixel(e.doc().active(), 60, 60), [0; 4]);
    assert_eq!(e.doc().pixel(e.doc().active(), 90, 20), [30, 40, 50, 127]);
}
