//! Workflow choice belongs to the whole document, not to a page or workspace.
use crate::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkflowKind {
    #[default]
    Blank,
    Illustration,
    Comic,
}
impl WorkflowKind {
    pub(crate) fn is_blank(&self) -> bool {
        *self == Self::Blank
    }
    pub fn name(self, l: Lang) -> &'static str {
        let words = match self {
            Self::Blank => [
                "從空白開始",
                "从空白开始",
                "白紙から始める",
                "Start blank",
                "빈 화면에서 시작",
            ],
            Self::Illustration => [
                "畫插畫",
                "画插画",
                "イラストを描く",
                "Illustration",
                "일러스트 그리기",
            ],
            Self::Comic => ["畫漫畫", "画漫画", "マンガを描く", "Comics", "만화 그리기"],
        };
        words[match l {
            Lang::Zh => 0,
            Lang::ZhHans => 1,
            Lang::Ja => 2,
            Lang::En => 3,
            Lang::Ko => 4,
        }]
    }
}
impl Snapshot {
    pub fn workflow(&self) -> WorkflowKind {
        self.workflow
    }
}
impl Engine {
    pub fn init_workflow(&mut self, kind: WorkflowKind) -> bool {
        self.init_workflow_with_pages(kind, 1)
    }
    /// Only initialize a new, untouched sheet. Initial pages are not user edits.
    pub fn init_workflow_with_pages(&mut self, kind: WorkflowKind, count: usize) -> bool {
        if !(1..=MAX_PAGES).contains(&count)
            || (count != 1 && kind != WorkflowKind::Comic)
            || self.state.version != 0
            || self.state.page_count() != 1
            || self.state.total_tiles() != 0
            || !self.state.workflow.is_blank()
            || self.can_undo()
            || self.can_redo()
            || self.is_drawing()
            || self.quick.is_some()
        {
            return false;
        }
        let s = &mut self.state;
        let mut pages = Vec::with_capacity(count - 1);
        for n in 2..=count {
            let Some(mut p) = Page::new(s.w, s.h, 1) else {
                return false;
            };
            p.label = n.to_string();
            pages.push(Arc::new(p));
        }
        s.others = pages;
        s.workflow = kind;
        true
    }
    pub fn set_workflow(&mut self, kind: WorkflowKind) -> bool {
        if self.is_drawing() || self.quick.is_some() || self.state.workflow == kind {
            return false;
        }
        self.edit(|s| {
            s.workflow = kind;
            true
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn workflows_survive_reopen_per_document_and_per_book() {
        for kind in [
            WorkflowKind::Blank,
            WorkflowKind::Comic,
            WorkflowKind::Illustration,
        ] {
            let mut e = Engine::new(95, 72, 1).unwrap();
            let pages = if kind == WorkflowKind::Comic { 5 } else { 1 };
            assert!(e.init_workflow_with_pages(kind, pages));
            assert_eq!(e.history_position(), (0, 0));
            let raw = e.doc().try_encode().unwrap();
            let mut open = Engine::decode(&raw).unwrap();
            assert_eq!(open.doc().workflow(), kind);
            assert_eq!(open.doc().page_count(), pages);
            assert_eq!(open.doc().page_index(), 0);
            assert_eq!(open.doc().total_tiles(), 0);
            let target = if kind == WorkflowKind::Blank {
                WorkflowKind::Illustration
            } else {
                WorkflowKind::Blank
            };
            assert!(open.set_workflow(target));
            assert_eq!(open.doc().workflow(), target);
            assert!(open.undo());
            assert_eq!(open.doc().workflow(), kind);
            assert!(open.redo());
            assert_eq!(open.doc().workflow(), target);
            assert_eq!(open.doc().page_count(), pages);
        }
    }
    #[test]
    fn blank_defaults_no_initial_history_or_reinitializing_a_drawing() {
        let mut e = Engine::new(500, 400, 1).unwrap();
        let old = e.doc().try_encode().unwrap();
        assert_eq!(
            Engine::decode(&old).unwrap().doc().workflow(),
            WorkflowKind::Blank
        );
        for n in [0, MAX_PAGES + 1] {
            assert!(!e.init_workflow_with_pages(WorkflowKind::Comic, n));
        }
        assert_eq!(old, e.doc().try_encode().unwrap());
        assert!(e.add_layer("sketch"));
        assert!(!e.init_workflow(WorkflowKind::Comic));
        assert_eq!(e.doc().layer_count(), 2);
    }
}
