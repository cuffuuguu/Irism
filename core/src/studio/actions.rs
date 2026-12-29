//! Artist-recorded menu operations run on a private snapshot, then commit
//! once. File, network, input synthesis and application commands are absent.
use super::*;
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RecordedAction {
    pub command: String,
    pub argument: String,
}
impl RecordedAction {
    pub fn allowed(&self) -> bool {
        if self.command.len() > 80 || self.argument.len() > 1024 || self.argument.contains('\0') {
            return false;
        }
        match self.command.as_str() {
            "layer.name" | "layer.add" | "layer.duplicate" | "layer.group" | "layer.ungroup"
            | "layer.merge" | "layer.up" | "layer.down" | "layer.out" | "layer.lock"
            | "layer.visible" | "layer.alpha" | "layer.clip" | "layer.opacity"
            | "layer.reference" | "layer.practice" | "mask.add" | "mask.hide" | "mask.edit"
            | "mask.toggle" | "mask.apply" | "mask.remove" | "fill" | "fill.bg" | "clear"
            | "invert" | "grey" | "blur" | "tone" | "hsv" | "levels" | "threshold" | "balance"
            | "sel.all" | "sel.none" | "sel.alpha" | "sel.feather" | "sel.invert" | "transform"
            | "flip.x" | "flip.y" | "warp" | "crop" | "canvas.scale" | "canvas.size" | "dpi"
            | "color.fg" | "color.bg" | "color.swap" | "color.reset" | "brush.alpha" => true,
            v if v.starts_with("blend.") => {
                v[6..].parse::<usize>().is_ok_and(|i| i < Blend::ALL.len())
            }
            _ => false,
        }
    }
}
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ActionSet {
    pub name: String,
    pub actions: Vec<RecordedAction>,
}
impl ActionSet {
    pub fn valid(&self) -> bool {
        !self.name.trim().is_empty()
            && self.name.len() <= 180
            && !self.name.contains('\0')
            && (1..=64).contains(&self.actions.len())
            && self.actions.iter().all(RecordedAction::allowed)
    }
}
impl Studio {
    /// Run only the current user's recorded, local menu operations. A failed
    /// step discards every partial change and leaves undo and redo untouched.
    pub fn run_actions(&mut self, recipe: &ActionSet) -> Result<(), usize> {
        if self.busy() || !recipe.valid() {
            return Err(0);
        }
        let snapshot = self.e.snapshot().ok_or(0usize)?;
        let mut next = Self::new(Engine::from_snapshot(snapshot));
        next.prefs = self.prefs.clone();
        next.brush = self.brush;
        next.bg = self.bg;
        next.dynamics = self.dynamics;
        next.tool = self.tool;
        next.e.selection = self.e.selection.clone();
        next.e.target = self.e.target;
        for (i, action) in recipe.actions.iter().enumerate() {
            match next.action(&action.command, &action.argument) {
                Ok(true) => (),
                Ok(false)
                    if matches!(
                        action.command.as_str(),
                        "layer.name" | "layer.opacity" | "dpi"
                    ) || action.command.starts_with("blend.") => {}
                _ => return Err(i + 1),
            }
        }
        if next.doc().version() != self.doc().version() {
            let staged = next.e.state;
            if !self.e.edit(move |d| {
                *d = staged;
                true
            }) {
                return Err(recipe.actions.len());
            }
        }
        self.e.selection = next.e.selection;
        self.e.target = next.e.target;
        self.brush = next.brush;
        self.bg = next.bg;
        self.e.invalidate();
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn step(cmd: &str, arg: &str) -> RecordedAction {
        RecordedAction {
            command: cmd.into(),
            argument: arg.into(),
        }
    }
    #[test]
    fn batch_commit_reverts_all_and_failed_step_leaves_nothing() {
        let mut w = Studio::new(Engine::new(75, 92, 1).unwrap());
        let original = w.e.doc().encode();
        let mut steps = ActionSet {
            name: "ink".into(),
            actions: vec![
                step("layer.add", ""),
                step("layer.name", "線"),
                step("layer.opacity", "60"),
                step("fill", ""),
            ],
        };
        steps.actions.push(step("mask.apply", ""));
        assert_eq!(w.run_actions(&steps), Err(5));
        assert_eq!(w.doc().encode(), original);
        assert!(!w.e.can_undo());
        steps.actions.pop();
        w.run_actions(&steps).unwrap();
        assert_eq!(w.doc().layer_count(), 2);
        assert_eq!(w.doc().current().name, "線");
        assert_eq!(w.doc().current().opacity, 153);
        assert!(w.e.undo());
        assert_eq!(w.doc().layer_count(), 1);
        assert!(!w.e.can_undo());
        steps.actions.push(step("file.save", ""));
        assert_eq!(w.run_actions(&steps), Err(0));
        assert!(w.e.can_redo())
    }
}
