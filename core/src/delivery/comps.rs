//! A name joins independent, page-local visibility snapshots. Never match
//! layers by position, display name, or an ID from a different page.
use super::*;
use std::{collections::BTreeMap, ffi::OsStr, sync::Arc};

const MAX_COMPS: usize = 32;
type Visibility = Vec<(u32, bool)>;

#[derive(Clone, Default, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub(crate) struct LayerComps(Arc<BTreeMap<String, Arc<Visibility>>>);

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name == name.trim()
        && !name.ends_with('.')
        && name.encode_utf16().count() <= 48
        && !name
            .chars()
            .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
}

impl LayerComps {
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn valid(&self, next: u32) -> bool {
        self.0.len() <= MAX_COMPS
            && self.0.iter().all(|(name, values)| {
                valid_name(name)
                    && (1..=MAX_LAYERS).contains(&values.len())
                    && values.iter().all(|&(id, _)| id > 0 && id < next)
                    && values.windows(2).all(|pair| pair[0].0 < pair[1].0)
            })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayerCompError {
    Pages,
    Names,
    Limit(usize),
    Missing { page: usize, name: String },
    LayersChanged { page: usize, name: String },
    Delivery(DeliveryIssue),
    Busy,
}

impl Page {
    pub fn layer_comp_names(&self) -> impl Iterator<Item = &str> {
        self.comps.0.keys().map(String::as_str)
    }

    fn capture_visibility(&self) -> Visibility {
        let mut layers: Visibility = self.layers.iter().map(|l| (l.id, l.hidden)).collect();
        layers.sort_unstable_by_key(|v| v.0);
        layers
    }

    // Called only after the full page range has passed preflight.
    fn restore_visibility(&mut self, name: &str) {
        let saved = &self.comps.0[name];
        for layer in &mut self.layers {
            let pos = saved.binary_search_by_key(&layer.id, |v| v.0).unwrap();
            layer.hidden = saved[pos].1;
        }
    }
}

impl Snapshot {
    fn check_comp_pages(&self, pages: &[usize]) -> Result<(), LayerCompError> {
        let mut seen = BTreeSet::new();
        if pages.is_empty()
            || pages
                .iter()
                .any(|&i| i >= self.page_count() || !seen.insert(i))
        {
            return Err(LayerCompError::Pages);
        }
        Ok(())
    }

    fn check_comps(
        &self,
        pages: &[usize],
        names: &[&str],
        apply: bool,
    ) -> Result<(), LayerCompError> {
        self.check_comp_pages(pages)?;
        if names.is_empty()
            || names.len() > MAX_COMPS * MAX_PAGES
            || names.iter().copied().collect::<BTreeSet<_>>().len() != names.len()
            || names.iter().any(|n| !valid_name(n))
        {
            return Err(LayerCompError::Names);
        }
        for &page in pages {
            let p = self.sheet(page).unwrap();
            let current = p.capture_visibility();
            for &name in names {
                let Some(saved) = p.comps.0.get(name) else {
                    return Err(LayerCompError::Missing {
                        page,
                        name: name.into(),
                    });
                };
                // A new visible layer could leak into a supposedly text-free edition.
                if apply && !current.iter().map(|v| v.0).eq(saved.iter().map(|v| v.0)) {
                    return Err(LayerCompError::LayersChanged {
                        page,
                        name: name.into(),
                    });
                }
            }
        }
        Ok(())
    }

    fn comp_sheet_mut(&mut self, index: usize) -> &mut Page {
        if self.index == index {
            &mut self.page
        } else {
            Arc::make_mut(&mut self.others[index - usize::from(index > self.index)])
        }
    }

    /// Produce one transparent PNG per (name, page), in the caller's order.
    /// All files share the normal delivery job's staging and cancellation.
    pub fn plan_layer_comps(
        &self,
        pages: &[usize],
        names: &[&str],
    ) -> Result<DeliveryPlan, LayerCompError> {
        self.check_comps(pages, names, true)?;
        let options = DeliveryOptions::new(
            DeliveryMode::Images {
                format: Raster::Png,
                transparent: true,
            },
            pages.to_vec(),
        );
        let mut plan = self
            .plan_delivery(options)
            .map_err(LayerCompError::Delivery)?;
        plan.outputs *= names.len();
        if plan.outputs > MAX_FILES {
            return Err(LayerCompError::Delivery(DeliveryIssue::TooManyFiles));
        }
        plan.comp_names = names.iter().map(|s| s.to_string()).collect();
        Ok(plan)
    }
}

impl Engine {
    /// Capture each page's own eye icons. Existing entries of this name are updated.
    pub fn save_layer_comp(&mut self, pages: &[usize], name: &str) -> Result<(), LayerCompError> {
        self.doc().check_comp_pages(pages)?;
        if !valid_name(name) {
            return Err(LayerCompError::Names);
        }
        for &i in pages {
            let comps = &self.doc().sheet(i).unwrap().comps.0;
            if comps.len() >= MAX_COMPS && !comps.contains_key(name) {
                return Err(LayerCompError::Limit(i));
            }
        }
        self.edit(|s| {
            for &i in pages {
                let p = s.comp_sheet_mut(i);
                let saved = Arc::new(p.capture_visibility());
                Arc::make_mut(&mut p.comps.0).insert(name.to_owned(), saved);
            }
            true
        })
        .then_some(())
        .ok_or(LayerCompError::Busy)
    }

    /// Rename the stored visibility snapshot without recapturing today's eyes.
    pub fn rename_layer_comp(&mut self,page:usize,old:&str,new:&str)->Result<(),LayerCompError>{
        self.doc().check_comps(&[page],&[old],false)?;
        if !valid_name(new)||self.doc().sheet(page).unwrap().comps.0.contains_key(new){
            return Err(LayerCompError::Names);
        }
        self.edit(|doc|{
            let map=Arc::make_mut(&mut doc.comp_sheet_mut(page).comps.0);
            let Some(v)=map.remove(old) else{return false};
            map.insert(new.to_owned(),v);
            true
        }).then_some(()).ok_or(LayerCompError::Busy)
    }
    pub fn remove_layer_comp(&mut self, pages: &[usize], name: &str) -> Result<(), LayerCompError> {
        self.doc().check_comps(pages, &[name], false)?;
        self.edit(|s| {
            for &i in pages {
                Arc::make_mut(&mut s.comp_sheet_mut(i).comps.0).remove(name);
            }
            true
        })
        .then_some(())
        .ok_or(LayerCompError::Busy)
    }

    pub fn apply_layer_comp(&mut self, pages: &[usize], name: &str) -> Result<(), LayerCompError> {
        self.doc().check_comps(pages, &[name], true)?;
        self.edit(|s| {
            let tone = crate::glaze::Tone::new(s);
            for &i in pages {
                let active = s.index == i;
                let page = s.comp_sheet_mut(i);
                page.restore_visibility(name);
                // Engine::edit refreshes the active page itself.
                if !active {
                    crate::glaze::refresh_page(page, None, &tone, &mut BTreeSet::new());
                }
            }
            true
        })
        .then_some(())
        .ok_or(LayerCompError::Busy)
    }
}

impl DeliveryPlan {
    pub(super) fn comp_page(&self, index: usize, name: &str) -> Page {
        let mut page = self.doc.sheet(index).unwrap().clone();
        page.restore_visibility(name);
        if page.layers.iter().any(|l| l.extra.has_pigment) {
            let tone = crate::glaze::Tone::new(&self.doc);
            crate::glaze::refresh_page(&mut page, None, &tone, &mut BTreeSet::new());
        }
        page
    }

    pub(super) fn comp_paths(&self, base: &Path, stem: &OsStr) -> Vec<PathBuf> {
        let mut paths = Vec::with_capacity(self.outputs);
        for (i, name) in self.comp_names.iter().enumerate() {
            for sheet in &self.sheets {
                // An ordinal keeps even case-only name differences distinct on Windows.
                let mut file = stem.to_owned();
                file.push(format!("_{:02}_{name}_{:03}.png", i + 1, sheet.index + 1));
                paths.push(base.with_file_name(file));
            }
        }
        paths
    }
}
