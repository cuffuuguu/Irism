use super::*;
use std::path::Path;

impl Studio {
    /// A trial shares the immutable tip and local library. A later edit of
    /// either Studio's tip controls still uses copy-on-write.
    pub(crate) fn copy_trial_tip(&mut self, source: &Studio, bind_library: bool) {
        if bind_library {
            self.library_path.clone_from(&source.library_path);
            // The coach's private practice pad compares unmodified brush sizes.
            self.prefs.adaptive_diameter = false;
        }
        self.imported.clone_from(&source.imported);
    }
    /// Bind before applying preferences. Merely starting a new installation
    /// does not create/open the database or load the entire catalogue.
    pub fn set_brush_library(&mut self, path: &Path) {
        self.library_path = Some(path.to_owned())
    }
    pub fn brush_library(&self) -> Result<BrushLibrary, BrushIssue> {
        BrushLibrary::open(self.library_path.as_deref().ok_or(BrushIssue::Storage)?)
            .map(|db| db.in_language(self.lang()))
    }
    pub fn imported_id(&self) -> Option<i64> {
        self.imported.as_ref().and_then(|b| b.preset.library_id)
    }
    pub fn brush_title(&self) -> &str {
        self.imported
            .as_ref()
            .map_or(self.tool.title(self.lang()), |v| v.title_in(self.lang()))
    }
    pub fn select_brush(&mut self, brush: ImportedBrush) -> Result<(), BrushIssue> {
        if self.busy() || !brush.preset.valid() {
            return Err(BrushIssue::Invalid);
        }
        self.leave_cleanup_brush();
        self.remember();
        self.resume_scene_draft();
        self.tool = brush.preset.tool;
        self.brush.tip = self.tool.preset().0;
        self.brush.diameter = brush.preset.size;
        self.brush.opacity = brush.preset.opacity;
        self.dynamics = brush.preset.dynamics;
        self.imported = Some(Arc::new(brush));
        Ok(())
    }
    pub fn select_library_brush(&mut self, id: i64) -> Result<(), BrushIssue> {
        self.select_brush(self.brush_library()?.get(id)?)
    }
    pub fn rename_library_brush(&mut self, id: i64, name: &str) -> Result<(), BrushIssue> {
        if self.busy() {
            return Err(BrushIssue::Invalid);
        }
        self.brush_library()?.rename(id, name)?;
        if self.imported_id() == Some(id)
            && let Some(brush) = self.imported.as_mut()
        {
            Arc::make_mut(brush).preset.name = crate::brush_library::clean_name(name);
        }
        Ok(())
    }
    pub fn remove_library_brush(&mut self, id: i64) -> Result<(), BrushIssue> {
        if self.busy() {
            return Err(BrushIssue::Invalid);
        }
        self.brush_library()?.remove(id)?;
        self.prefs.favorites.retain(|b| b.library_id != Some(id));
        if self.imported_id() == Some(id) {
            self.choose(self.tool)
        }
        Ok(())
    }
    pub(super) fn missing_custom(&self) -> &'static str {
        self.lang().text("找不到這支本機筆刷。原筆跡已保留，請重新匯入或另選筆刷。",
            "ローカルのブラシが見つかりません。描画済みの線は残ります。再読み込みするか別のブラシを選んでください。",
            "Local brush unavailable. Existing strokes are preserved. Reimport the brush or select another.")
    }
    pub(super) fn apply_brush(&mut self, preset: &StoredBrush) -> Result<(), BrushIssue> {
        if let Some(id) = preset.library_id {
            let mut b = self.brush_library()?.get(id)?;
            // Older preferences have no material override. In that case the
            // library may already carry the user's newer CSP mix settings.
            b.preset.tip_controls = preset.tip_controls.or(b.preset.tip_controls);
            self.select_brush(b)?
        } else {
            self.choose(preset.tool)
        }
        self.dynamics = preset.dynamics;
        self.brush.diameter = preset.size;
        self.brush.opacity = preset.opacity;
        Ok(())
    }
}
