//! Present a transient liquify field through the normal colour-managed view.
//! The persistent engine remains the only source for saving and undo.
use super::Session;

#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn iw_liquid_active(ptr: *const Session) -> bool {
    unsafe { ptr.as_ref() }.is_some_and(|s| s.workspace.liquid.is_some())
}

pub(super) fn bounds(s: &mut Session) -> Option<[usize; 4]> {
    match &mut s.workspace.liquid {
        Some((_, stroke)) => stroke.working_preview().dirty_bounds(),
        None => s.engine.dirty_bounds(),
    }
}

pub(super) fn render(s: &mut Session) -> usize {
    if let Some((_, stroke)) = &mut s.workspace.liquid {
        let preview = stroke.working_preview();
        // The two engines write to the same retained surface. Remember every
        // displayed tile on the original so dropping the preview restores it
        // even after a cancelled gesture, bad packet or rejected commit.
        s.engine.dirty.extend(preview.dirty.iter().copied());
        preview.render(&mut s.view, false)
    } else {
        s.engine.render(&mut s.view, false)
    }
}
