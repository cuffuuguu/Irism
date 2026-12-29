use super::*;
use plist::Value;
use std::collections::{HashMap, HashSet};

type Archive<'a> = zip::ZipArchive<Cursor<&'a [u8]>>;

fn member(zip: &mut Archive<'_>, path: &str, limit: usize) -> Result<Vec<u8>> {
    let file = zip.by_name(path).map_err(|_| BrushIssue::Invalid)?;
    if file.size() > limit as u64 {
        return Err(BrushIssue::TooLarge);
    }
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| BrushIssue::Invalid)?;
    if bytes.len() > limit {
        return Err(BrushIssue::TooLarge);
    }
    Ok(bytes)
}
fn plist(bytes: &[u8]) -> Option<Value> {
    if bytes.len() > MIB {
        return None;
    }
    Value::from_reader(Cursor::new(bytes)).ok()
}
struct Metadata<'a> {
    objects: &'a [Value],
    dict: &'a plist::Dictionary,
}
impl<'a> Metadata<'a> {
    fn new(root: &'a Value) -> Option<Self> {
        let root = root.as_dictionary()?;
        let objects = root
            .get("$objects")
            .and_then(Value::as_array)
            .map_or(&[][..], |v| v.as_slice());
        let idx = root
            .get("$top")
            .and_then(Value::as_dictionary)
            .and_then(|d| d.get("root"))
            .and_then(Value::as_uid)
            .map_or(1, |uid| uid.get() as usize);
        let dict = if objects.is_empty() {
            root
        } else {
            objects.get(idx)?.as_dictionary()?
        };
        Some(Self { objects, dict })
    }
    fn field(&self, key: &str) -> Option<&'a Value> {
        let value = self.dict.get(key)?;
        match value.as_uid() {
            Some(uid) => self.objects.get(uid.get() as usize),
            None => Some(value),
        }
    }
    fn text(&self, k: &str) -> Option<&'a str> {
        self.field(k)?
            .as_string()
            .filter(|x| *x != "$null" && !x.is_empty())
    }
    fn numeric(&self, keys: &[&str]) -> Option<f32> {
        keys.iter().find_map(|k| {
            let v = self.field(k)?;
            v.as_real()
                .map(|v| v as f32)
                .or_else(|| v.as_signed_integer().map(|v| v as f32))
                .filter(|v| v.is_finite())
        })
    }
    fn unit(&self, keys: &[&str], default: f32) -> f32 {
        self.numeric(keys)
            .map_or(default, |v| if v > 1. { v / 100. } else { v })
            .clamp(0., 1.)
    }
    fn yes(&self, key: &str) -> bool {
        self.field(key).and_then(Value::as_boolean).unwrap_or(false)
    }
    fn apply(&self, b: &mut ImportedBrush) {
        if let Some(name) = self.text("name") {
            b.preset.name = clean_name(name)
        }
        // Some versions store a normalized size slider instead of an absolute
        // diameter. A normalized slider has no unambiguous document pixel scale.
        let size = self.numeric(&["diameter", "brushSize", "size", "maximumSize", "maxSize"]);
        if let Some(s) = size.filter(|v| *v > 1.) {
            b.preset.size = s.min(2048.)
        } else {
            b.partial = true
        }
        b.preset.opacity = (self.unit(&["opacity", "maximumOpacity", "maxOpacity"], 1.) * 255.)
            .round()
            .max(1.) as u8;
        let d = &mut b.preset.dynamics;
        d.spacing = self
            .unit(&["plotSpacing", "strokeSpacing", "spacing"], d.spacing)
            .max(0.01);
        d.flow = self
            .unit(&["renderingFlow", "flow", "dynamicsFlow"], 1.)
            .max(0.01);
        d.min_size = 1.
            - self.unit(
                &["dynamicsPressureSize", "pressureSize", "pencilPressureSize"],
                1. - d.min_size,
            );
        d.opacity_pressure = self.unit(
            &[
                "dynamicsPressureOpacity",
                "pressureOpacity",
                "pencilPressureOpacity",
            ],
            0.,
        );
        d.stabilizer = self.unit(&["plotStreamLine", "streamLine", "stabilization"], 0.);
        d.aspect = self.unit(&["shapeRoundness", "shapeAspect"], 1.).max(0.05);
        d.angle = self.numeric(&["shapeAngle", "angle"]).unwrap_or(0.) % 360.;
        d.tilt = self.yes("shapeAzimuth");
        let m = &mut b.mapping;
        m.flow_pressure = self.unit(&["dynamicsPressureFlow", "pressureFlow"], 0.);
        let m = &mut m.controls;
        m.grain_depth = self.unit(&["grainDepth", "grainIntensity"], 1.);
        m.grain_scale = self
            .numeric(&["grainScale"])
            .unwrap_or(1.)
            .clamp(0.01, 100.);
        m.invert_grain = self.yes("grainInverted");
        m.reverse_x = self.yes("shapeFlipX");
        m.reverse_y = self.yes("shapeFlipY");
        m.follow = self.numeric(&["shapeRotation"]).is_some_and(|v| v >= 0.99);
        b.mapping.angle_jitter = if self.yes("shapeRandomised") {
            1.
        } else {
            self.unit(&["shapeScatter"], 0.)
        };
        b.mapping.size_jitter = self.unit(&["dynamicsJitterSize"], 0.);
        if self.yes("shapeInverted") {
            let tip = &b.shapes[0];
            let [w, h] = tip.size();
            if let Ok(mask) = Mask::new(w, h, tip.bytes().iter().map(|v| 255 - v).collect()) {
                b.shapes[0] = mask;
            }
        }
        b.partial |= b.grain.is_none() && self.text("bundledGrainPath").is_some();
    }
}

fn one(
    zip: &mut Archive<'_>,
    lookup: &HashMap<String, String>,
    prefix: &str,
    fallback: &str,
    set: bool,
) -> Result<ImportedBrush> {
    let file = |names: &[&str]| {
        names
            .iter()
            .find_map(|n| lookup.get(&format!("{prefix}{n}")))
    };
    let mut b = ImportedBrush::new(
        fallback,
        if set {
            BrushFormat::Brushset
        } else {
            BrushFormat::Brush
        },
    );
    let shape = file(&["shape.png", "shape.jpg", "shape.jpeg"]).ok_or(BrushIssue::MissingTip)?;
    let tip = Mask::decode(&member(zip, shape, 64 * MIB)?, Polarity::Light)?;
    b.preset.size = tip.diameter().min(128.);
    b.shapes.push(tip);
    if let Some(g) = file(&["grain.png", "grain.jpg", "grain.jpeg"]) {
        b.grain = member(zip, g, 64 * MIB)
            .and_then(|v| Mask::decode(&v, Polarity::Grain))
            .ok();
        b.partial = b.grain.is_none();
    }
    let info = file(&["brush.archive"])
        .and_then(|k| member(zip, k, MIB).ok())
        .and_then(|v| plist(&v));
    if let Some(meta) = info.as_ref().and_then(Metadata::new) {
        meta.apply(&mut b)
    } else {
        b.partial = true
    }
    Ok(b)
}

pub(super) fn decode(data: &[u8], fallback: &str, set: bool) -> Result<BrushPack> {
    let mut zip = zip::ZipArchive::new(Cursor::new(data)).map_err(|_| BrushIssue::Invalid)?;
    if zip.len() > 32768 {
        return Err(BrushIssue::TooLarge);
    }
    let mut names = HashMap::new();
    let mut ordered = vec![];
    for path in zip.file_names() {
        let path = path.map_err(|_| BrushIssue::Invalid)?;
        if path.len() > 1024 || path.contains("..") || path.starts_with("__MACOSX/") {
            continue;
        }
        let k = path.to_ascii_lowercase();
        if k.contains("/reset/") || k.starts_with("reset/") || k.contains("/quicklook/") {
            continue;
        }
        if let Some(dir) = k
            .strip_suffix("brush.archive")
            .or_else(|| k.strip_suffix("shape.png"))
            && dir.matches('/').count() <= 1
        {
            ordered.push(dir.to_owned())
        }
        if set && k.ends_with(".brush") && !k.contains('/') {
            ordered.push(k.clone())
        }
        names.insert(k, path.to_string());
    }
    let mut members = vec![];
    if set
        && let Some(p) = names.get("brushset.plist")
        && let Some(info) = member(&mut zip, p, MIB).ok().and_then(|v| plist(&v))
        && let Some(ids) = info
            .as_dictionary()
            .and_then(|d| d.get("brushes"))
            .and_then(Value::as_array)
    {
        for id in ids
            .iter()
            .filter_map(Value::as_string)
            .filter(|s| s.len() <= 1024)
        {
            let key = id.to_ascii_lowercase();
            members.push(if names.contains_key(&key) && key.ends_with(".brush") {
                key
            } else {
                format!("{key}/")
            })
        }
    }
    members.extend(ordered);
    let mut visited = HashSet::new();
    let mut out = BrushPack::default();
    for dir in members {
        if !visited.insert(dir.clone()) {
            continue;
        }
        if visited.len() > MAX_PRESETS {
            return Err(BrushIssue::TooLarge);
        }
        let name = if set {
            format!("{fallback} · {}", visited.len())
        } else {
            fallback.to_owned()
        };
        let entry = if dir.ends_with(".brush") && set {
            let path = names.get(&dir).ok_or(BrushIssue::Invalid)?;
            member(&mut zip, path, 64 * MIB)
                .and_then(|v| decode(&v, &name, false))
                .and_then(|p| p.brushes.into_iter().next().ok_or(BrushIssue::MissingTip))
        } else {
            one(&mut zip, &names, &dir, &name, set)
        };
        match entry {
            Ok(b) => out.push(b)?,
            Err(BrushIssue::TooLarge) => return Err(BrushIssue::TooLarge),
            Err(_) => out.skipped += 1,
        }
    }
    Ok(out)
}
