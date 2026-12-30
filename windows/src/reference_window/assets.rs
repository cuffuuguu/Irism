//! The only file access in the 3D panel is an explicit file-picker choice.
//! Decode a bounded, embedded static mesh. Do not resolve material filenames.
use super::*;
use std::{io::Read, sync::Arc};

pub(super) fn read_mesh(path: &Path, l: Lang) -> Result<Arc<MeshAsset>, String> {
    let error = l.text(
        "無法讀取模型檔案。",
        "モデルファイルを読み込めません。",
        "Cannot read this model file.",
    );
    let mut file = std::fs::File::open(path)
        .map_err(|_| error)?
        .take(MAX_ASSET_BYTES as u64 + 1);
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(|_| error)?;
    MeshAsset::parse(&bytes)
        .map(Arc::new)
        .map_err(|e| e.message(l).into())
}
impl App {
    /// The inline guide owns its target. An independent observer may be
    /// inspecting a different scene, so do not infer this ID from its tab.
    pub(crate) unsafe fn import_reference_mesh(
        &mut self,
        owner: HWND,
        id: u32,
    ) -> Result<(), String> {
        if self.work.doc().scene(id).is_none()
            || !self.choose_scene_asset(owner, Some(id), false)?
        {
            return Ok(());
        }
        self.work.helpers = true;
        let l = self.work.lang();
        let dark = self.painter();
        let d = self.work.doc();
        self.observer.version = Some((d.id(), d.version(), d.page_index(), dark, l));
        self.observer.start(self.hwnd, l, dark)
    }

    pub(super) unsafe fn choose_scene_asset(
        &mut self,
        owner: HWND,
        target: Option<u32>,
        replace: bool,
    ) -> Result<bool, String> {
        let l = self.work.lang();
        let scene = target.and_then(|id| self.work.doc().scene(id));
        if let Some(view) = scene {
            if view.locks.objects
                || target
                    .and_then(|id| self.work.doc().find(id))
                    .is_none_or(|i| !self.work.doc().editable(i))
            {
                return Err(l
                    .text(
                        "請先顯示並解鎖參考圖層與物件。",
                        "参照レイヤーを表示し、レイヤーと物体のロックを解除してください。",
                        "Show and unlock the reference layer and its objects.",
                    )
                    .into());
            }
            if !replace && view.props.len() >= 48 {
                return Err(l
                    .text(
                        "場景最多可放 48 個物件。",
                        "物体は 1 シーン 48 個までです。",
                        "A scene supports up to 48 objects.",
                    )
                    .into());
            }
        }
        let replacing = if replace {
            let Some(s) = scene.filter(|s| !s.props.is_empty()) else {
                return Err(l
                    .text(
                        "請先選擇要替換的物件。",
                        "置き換える物体を選択してください。",
                        "Select an object to replace.",
                    )
                    .into());
            };
            if owner == self.observer.hwnd && s.props.get(self.observer.prop).is_some() {
                Some(self.observer.prop)
            } else {
                let index = actions::select_item(
                    owner,
                    s.props
                        .iter()
                        .enumerate()
                        .map(|(i, p)| format!("{} · {}", i + 1, p.name(l))),
                    self.observer.prop,
                );
                if index.is_none() {
                    return Ok(false);
                }
                index
            }
        } else {
            None
        };
        let Some(path) = dialogs::choose_file(
            owner,
            true,
            "OBJ / GLB\0*.obj;*.glb\0OBJ\0*.obj\0GLB\0*.glb\0",
            "obj",
            "",
        ) else {
            return Ok(false);
        };
        self.load_scene_asset(target, replacing, read_mesh(&path, l)?)?;
        Ok(true)
    }

    pub(crate) fn load_scene_asset(
        &mut self,
        target: Option<u32>,
        replacing: Option<usize>,
        asset: Arc<MeshAsset>,
    ) -> Result<(), String> {
        let l = self.work.lang();
        let error=l.text(
            "未套用模型，請確認圖層、鎖定狀態及場景總面數（最多 98,304 個匯入三角面）。",
            "適用できません。レイヤー、ロック、読み込み三角形の合計（98,304 以下）を確認してください。",
            "Cannot apply this mesh. Check layers, locks and the limit of 98,304 imported triangles per scene.");
        if let Some(id) = target {
            if !self.work.e.import_scene_asset(id, replacing, asset) {
                return Err(error.into());
            }
            self.observer.choose(self.work.doc(), id);
            self.observer.prop =
                replacing.unwrap_or_else(|| self.work.doc().scene(id).unwrap().props.len() - 1);
        } else {
            if replacing.is_some() {
                return Err(error.into());
            }
            let mut scene = Scene {
                camera: Camera {
                    focus: vec3(0., 0.3, 0.),
                    distance: 1.73,
                    ..Camera::default()
                },
                figures: Vec::new(),
                props: vec![Prop::new(PropKind::Box, Vec3::ZERO)],
                ..Scene::default()
            };
            if !scene.replace_asset(0, asset) {
                return Err(error.into());
            }
            self.insert_reference(scene)?;
        }
        self.observer.tab = Tab::Props;
        self.observer.compact = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn importing_from_the_guide_targets_its_reference_even_with_no_objects() {
        let mut a =
            App::init(std::env::temp_dir().join(format!("irism-mesh-{}", blank().doc().id())));
        a.work.install(Engine::new(144, 120, 1).unwrap());
        let scene = Scene {
            figures_only: true,
            ..Scene::default()
        };
        let id = a.work.e.add_scene("A", scene.clone(), 128).unwrap();
        let mut other = Scene::default();
        other.props.push(Prop::new(PropKind::Box, Vec3::ZERO));
        let second = a.work.e.add_scene("B", other.clone(), 128).unwrap();
        a.observer.choose(a.work.doc(), second);
        let mesh=Arc::new(MeshAsset::parse(b"v -2 0 2\nv 2 0 2\nv 2 0 -2\nv -2 0 -2\nv 0 4 0\nf 1 2 5\nf 2 3 5\nf 3 4 5\nf 4 1 5\nf 4 3 2 1\n").unwrap());
        a.load_scene_asset(Some(id), None, mesh.clone()).unwrap();
        let loaded = a.work.doc().scene(id).unwrap();
        assert_eq!(loaded.props.len(), 1);
        assert_eq!(loaded.props[0].asset.as_ref(), Some(&mesh));
        assert!(!loaded.figures_only);
        assert_eq!(loaded.figures, scene.figures);
        assert_eq!(loaded.camera, scene.camera);
        assert_eq!(a.observer.linked(a.work.doc()), Some(id));
        assert_eq!(a.observer.tab, Tab::Props);
        assert_eq!(a.work.doc().scene(second), Some(&other));
        assert!(a.work.e.undo());
        assert_eq!(a.work.doc().scene(id), Some(&scene));
        a.load_scene_asset(Some(second), None, mesh).unwrap();
        assert_eq!(a.work.doc().scene(second).unwrap().props[0], other.props[0]);
        assert_eq!(a.observer.prop, 1);
    }
}
