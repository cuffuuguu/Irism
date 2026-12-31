//! Local, data-only mesh import. Quantize once, store only indexed geometry.
//! No paths, material references, image data or executable content survive.
use super::*;

pub const MAX_ASSET_BYTES: usize = 8 * 1024 * 1024;
const VERTICES: usize = 32768;
const TRIANGLES: usize = 49152;
const RANGE: f32 = 32767.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssetError {
    Invalid,
    Unsupported,
    TooLarge,
    Empty,
}
use AssetError::*;
impl AssetError {
    pub fn message(self, l: Lang) -> &'static str {
        match self {
            Invalid => l.text(
                "模型資料或面索引不正確。",
                "モデルのデータまたは面の番号が正しくありません。",
                "Invalid geometry or face indices.",
            ),
            Unsupported => l.text(
                "請使用 OBJ 或未壓縮、內嵌資料的靜態 GLB 三角網格。",
                "OBJ または非圧縮のデータを内蔵した静的 GLB 三角形メッシュを使用してください。",
                "Use an OBJ or an uncompressed static GLB triangle mesh with embedded data.",
            ),
            TooLarge => l.text(
                "模型超過 8 MiB、32,768 頂點、49,152 三角面或格式限制。",
                "8 MiB、頂点 32,768、三角形 49,152 または形式の上限を超えています。",
                "Asset exceeds 8 MiB, 32,768 vertices, 49,152 triangles or a format limit.",
            ),
            Empty => l.text(
                "找不到可用的三角面。",
                "有効な三角形がありません。",
                "No usable triangles found.",
            ),
        }
    }
}
type Parsed<T> = Result<T, AssetError>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MeshAsset {
    pub(super) points: Vec<[i16; 3]>,
    pub(super) triangles: Vec<[u16; 3]>,
}
impl MeshAsset {
    pub fn parse(bytes: &[u8]) -> Parsed<Self> {
        if bytes.len() > MAX_ASSET_BYTES {
            return Err(TooLarge);
        }
        if bytes.starts_with(b"glTF") {
            return glb::parse(bytes);
        }
        let source = std::str::from_utf8(bytes).map_err(|_| Unsupported)?;
        let mut mesh = RawMesh::default();
        for line in source.trim_start_matches('\u{feff}').lines() {
            let mut fields = line
                .split('#')
                .next()
                .unwrap_or_default()
                .split_ascii_whitespace();
            match fields.next() {
                Some("v") => {
                    let mut number = || {
                        fields
                            .next()
                            .ok_or(Invalid)?
                            .parse::<f32>()
                            .map_err(|_| Invalid)
                    };
                    mesh.vertex(vec3(number()?, number()?, number()?))?;
                }
                Some("f") => {
                    let mut indices = Vec::new();
                    for field in fields {
                        if indices.len() >= 64 {
                            return Err(TooLarge);
                        }
                        let number = field
                            .split('/')
                            .next()
                            .ok_or(Invalid)?
                            .parse::<i64>()
                            .map_err(|_| Invalid)?;
                        let index = if number < 0 {
                            mesh.points.len() as i64 + number
                        } else {
                            number - 1
                        };
                        if index < 0 || index >= mesh.points.len() as i64 {
                            return Err(Invalid);
                        }
                        indices.push(index as u16);
                    }
                    mesh.polygon(indices)?;
                }
                // Ignore vt/vn, groups, colors and material library names.
                _ => {}
            }
        }
        mesh.finish()
    }
    pub fn triangle_count(&self) -> usize {
        self.triangles.len()
    }
    pub fn valid(&self) -> bool {
        (3..=VERTICES).contains(&self.points.len())
            && (1..=TRIANGLES).contains(&self.triangles.len())
            && self
                .triangles
                .iter()
                .all(|face| face.iter().all(|&i| (i as usize) < self.points.len()))
    }
    pub(super) fn point(&self, i: u16) -> Vec3 {
        Vec3::from_array(self.points[i as usize].map(|c| c as f32 / RANGE))
    }
}
#[derive(Default)]
struct RawMesh {
    points: Vec<Vec3>,
    triangles: Vec<[u16; 3]>,
}
impl RawMesh {
    fn vertex(&mut self, p: Vec3) -> Parsed<()> {
        if self.points.len() >= VERTICES {
            return Err(TooLarge);
        }
        if !p.is_finite() || p.abs().max_element() > 1e12 {
            return Err(Invalid);
        }
        self.points.push(p);
        Ok(())
    }
    fn face(&mut self, face: [u16; 3]) -> Parsed<()> {
        if self.triangles.len() >= TRIANGLES {
            return Err(TooLarge);
        }
        self.triangles.push(face);
        Ok(())
    }
    /// Clip concave OBJ n-gons in the polygon plane. Faces are limited to
    /// 64 corners in the reader; the common triangle/convex path is linear.
    fn polygon(&mut self, mut face: Vec<u16>) -> Parsed<()> {
        if face.len() > 3 && face.first() == face.last() {
            face.pop();
        }
        if face.len() < 3 {
            return Err(Invalid);
        }
        if face.len() == 3 {
            return self.face([face[0], face[1], face[2]]);
        }
        let p = |i: u16| self.points[i as usize].as_dvec3();
        let n = face.len();
        let origin = p(face[0]);
        let normal = (1..n - 1)
            .map(|k| (p(face[k]) - origin).cross(p(face[k + 1]) - origin))
            .sum::<glam::DVec3>();
        let side = |a, b, c| (p(b) - p(a)).cross(p(c) - p(a)).dot(normal);
        if (0..n).all(|i| side(face[i], face[(i + 1) % n], face[(i + 2) % n]) >= 0.) {
            for pair in face[1..].windows(2) {
                self.face([face[0], pair[0], pair[1]])?;
            }
            return Ok(());
        }
        let mut ears = Vec::with_capacity(n - 2);
        while face.len() > 3 {
            let count = face.len();
            let mut found = false;
            for i in 0..count {
                let a = face[(i + count - 1) % count];
                let b = face[i];
                let c = face[(i + 1) % count];
                if side(a, b, c) <= 0. {
                    continue;
                }
                if face.iter().any(|&v| {
                    v != a
                        && v != b
                        && v != c
                        && side(a, b, v) >= 0.
                        && side(b, c, v) >= 0.
                        && side(c, a, v) >= 0.
                }) {
                    continue;
                }
                ears.push([a, b, c]);
                face.remove(i);
                found = true;
                break;
            }
            if !found {
                return Err(Invalid);
            }
        }
        for tri in ears {
            self.face(tri)?;
        }
        self.face([face[0], face[1], face[2]])
    }
    fn finish(self) -> Parsed<MeshAsset> {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = Vec3::splat(f32::NEG_INFINITY);
        let mut remap = vec![u16::MAX; self.points.len()];
        let mut used = Vec::new();
        for &i in self.triangles.iter().flatten() {
            let p = *self.points.get(i as usize).ok_or(Invalid)?;
            if remap[i as usize] == u16::MAX {
                remap[i as usize] = used.len() as u16;
                used.push(p);
                lo = lo.min(p);
                hi = hi.max(p);
            }
        }
        let extent = (hi - lo).max_element();
        if extent < 1e-12 {
            return Err(Empty);
        }
        let center = lo + (hi - lo) * 0.5;
        let points: Vec<_> = used
            .into_iter()
            .map(|v| {
                ((v - center) * (2. * RANGE / extent))
                    .to_array()
                    .map(|c| c.round() as i16)
            })
            .collect();
        let triangles: Vec<_> = self
            .triangles
            .into_iter()
            .map(|f| f.map(|i| remap[i as usize]))
            .filter(|&f| {
                let [a, b, c] = f.map(|i| Vec3::from_array(points[i as usize].map(f32::from)));
                (b - a).cross(c - a).length_squared() > 0.
            })
            .collect();
        if triangles.is_empty() {
            return Err(Empty);
        }
        Ok(MeshAsset { points, triangles })
    }
}

// GLB 2.0 static subset. Read only the JSON and BIN chunks supplied by the
// caller. Buffer views may interleave attributes. Every accessor stays within
// both the parent view and the declared length of the embedded buffer.
mod glb {
    use super::*;
    use glam::Mat4;
    use serde_json::Value;

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Header {
        asset: Info,
        buffers: Vec<Buffer>,
        buffer_views: Vec<View>,
        accessors: Vec<Accessor>,
        meshes: Vec<Mesh>,
        nodes: Vec<Node>,
        scenes: Vec<SceneRoots>,
        #[serde(default)]
        scene: usize,
        #[serde(default)]
        extensions_required: Vec<String>,
    }
    #[derive(Deserialize)]
    struct Info {
        version: String,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Buffer {
        byte_length: usize,
        uri: Option<String>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct View {
        buffer: usize,
        #[serde(default)]
        byte_offset: usize,
        byte_length: usize,
        byte_stride: Option<usize>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Accessor {
        buffer_view: Option<usize>,
        #[serde(default)]
        byte_offset: usize,
        component_type: u32,
        count: usize,
        #[serde(rename = "type")]
        kind: String,
        sparse: Option<Value>,
        #[serde(default)]
        normalized: bool,
    }
    #[derive(Deserialize)]
    struct Mesh {
        primitives: Vec<Primitive>,
    }
    #[derive(Deserialize)]
    struct Primitive {
        attributes: Attributes,
        indices: Option<usize>,
        mode: Option<u32>,
        targets: Option<Value>,
    }
    #[derive(Deserialize)]
    struct Attributes {
        #[serde(rename = "POSITION")]
        position: usize,
    }
    #[derive(Deserialize)]
    struct Node {
        mesh: Option<usize>,
        #[serde(default)]
        children: Vec<usize>,
        matrix: Option<[f32; 16]>,
        translation: Option<[f32; 3]>,
        rotation: Option<[f32; 4]>,
        scale: Option<[f32; 3]>,
        skin: Option<usize>,
    }
    #[derive(Deserialize)]
    struct SceneRoots {
        nodes: Vec<usize>,
    }

    fn block(bytes: &[u8], start: usize, size: usize) -> Parsed<&[u8]> {
        bytes
            .get(start..start.checked_add(size).ok_or(Invalid)?)
            .ok_or(Invalid)
    }
    fn word(bytes: &[u8], offset: usize) -> Parsed<usize> {
        Ok(u32::from_le_bytes(block(bytes, offset, 4)?.try_into().map_err(|_| Invalid)?) as usize)
    }

    pub(super) fn parse(bytes: &[u8]) -> Parsed<MeshAsset> {
        if word(bytes, 4)? != 2 {
            return Err(Unsupported);
        }
        if word(bytes, 8)? != bytes.len() || block(bytes, 16, 4)? != b"JSON" {
            return Err(Invalid);
        }
        let json_size = word(bytes, 12)?;
        if json_size > 2 * 1024 * 1024 {
            return Err(TooLarge);
        }
        if !json_size.is_multiple_of(4) {
            return Err(Invalid);
        }
        let header: Header =
            serde_json::from_slice(block(bytes, 20, json_size)?).map_err(|_| Invalid)?;
        let offset = 20 + json_size;
        if header.asset.version != "2.0"
            || !header.extensions_required.is_empty()
            || header.buffers.len() != 1
            || header.buffers[0].uri.is_some()
            || block(bytes, offset + 4, 4)? != b"BIN\0"
        {
            return Err(Unsupported);
        }
        let bin_size = word(bytes, offset)?;
        if !bin_size.is_multiple_of(4)
            || bin_size > bytes.len()
            || offset + 8 + bin_size != bytes.len()
        {
            return Err(Invalid);
        }
        let bin = block(bytes, offset + 8, bin_size)?;
        let data = block(bin, 0, header.buffers[0].byte_length)?;
        if header.nodes.len() > 4096 {
            return Err(TooLarge);
        }
        let mut seen = vec![false; header.nodes.len()];
        let roots = &header.scenes.get(header.scene).ok_or(Invalid)?.nodes;
        let mut pending: Vec<_> = roots.iter().map(|&i| (i, Mat4::IDENTITY)).collect();
        let mut mesh = RawMesh::default();
        while let Some((i, parent)) = pending.pop() {
            let node = header.nodes.get(i).ok_or(Invalid)?;
            if std::mem::replace(&mut seen[i], true) {
                return Err(Invalid);
            }
            if node.skin.is_some() {
                return Err(Unsupported);
            }
            let local = if let Some(matrix) = node.matrix {
                if node.rotation.is_some()
                    || node.translation.is_some()
                    || node.scale.is_some()
                    || [matrix[3], matrix[7], matrix[11], matrix[15]] != [0., 0., 0., 1.]
                {
                    return Err(Invalid);
                }
                Mat4::from_cols_array(&matrix)
            } else {
                let q = Quat::from_array(node.rotation.unwrap_or([0., 0., 0., 1.]));
                if (q.length_squared() - 1.).abs() > 0.01 {
                    return Err(Invalid);
                }
                Mat4::from_scale_rotation_translation(
                    Vec3::from_array(node.scale.unwrap_or([1.; 3])),
                    q.normalize(),
                    Vec3::from_array(node.translation.unwrap_or([0.; 3])),
                )
            };
            let world = parent * local;
            if !world.is_finite() {
                return Err(Invalid);
            }
            pending.extend(node.children.iter().map(|&child| (child, world)));
            if let Some(index) = node.mesh {
                for primitive in &header.meshes.get(index).ok_or(Invalid)?.primitives {
                    header.primitive(data, primitive, world, &mut mesh)?;
                }
            }
        }
        mesh.finish()
    }

    impl Header {
        fn elements<'a>(
            &self,
            data: &'a [u8],
            a: &Accessor,
            width: usize,
        ) -> Parsed<impl Iterator<Item = &'a [u8]>> {
            if a.sparse.is_some() || a.normalized {
                return Err(Unsupported);
            }
            let view = self
                .buffer_views
                .get(a.buffer_view.ok_or(Unsupported)?)
                .ok_or(Invalid)?;
            let stride = view.byte_stride.unwrap_or(width);
            if view.buffer != 0 || stride < width || stride > 252 || a.count == 0 {
                return Err(Invalid);
            }
            let source = block(data, view.byte_offset, view.byte_length)?;
            let required = (a.count - 1)
                .checked_mul(stride)
                .and_then(|s| s.checked_add(width))
                .ok_or(Invalid)?;
            Ok(block(source, a.byte_offset, required)?
                .chunks(stride)
                .map(move |s| &s[..width]))
        }
        fn primitive(
            &self,
            data: &[u8],
            p: &Primitive,
            matrix: Mat4,
            out: &mut RawMesh,
        ) -> Parsed<()> {
            if p.mode.unwrap_or(4) != 4 || p.targets.is_some() {
                return Err(Unsupported);
            }
            let pos = self.accessors.get(p.attributes.position).ok_or(Invalid)?;
            if pos.kind != "VEC3" || pos.component_type != 5126 {
                return Err(Unsupported);
            }
            let first = out.points.len();
            if pos.count > VERTICES - first {
                return Err(TooLarge);
            }
            for xyz in self.elements(data, pos, 12)? {
                let raw = vec3(
                    f32::from_bits(word(xyz, 0)? as u32),
                    f32::from_bits(word(xyz, 4)? as u32),
                    f32::from_bits(word(xyz, 8)? as u32),
                );
                out.vertex(matrix.transform_point3(raw))?;
            }
            let indices: Vec<u16> = if let Some(index) = p.indices {
                let a = self.accessors.get(index).ok_or(Invalid)?;
                if a.kind != "SCALAR" {
                    return Err(Invalid);
                }
                if a.count > (TRIANGLES - out.triangles.len()) * 3 {
                    return Err(TooLarge);
                }
                let width = match a.component_type {
                    5121 => 1,
                    5123 => 2,
                    5125 => 4,
                    _ => return Err(Unsupported),
                };
                let mut list = Vec::with_capacity(a.count);
                for el in self.elements(data, a, width)? {
                    let mut bytes = [0; 4];
                    bytes[..width].copy_from_slice(el);
                    let id = u32::from_le_bytes(bytes) as usize;
                    if id >= pos.count {
                        return Err(Invalid);
                    }
                    list.push((first + id) as u16);
                }
                list
            } else {
                (first as u16..out.points.len() as u16).collect()
            };
            if !indices.len().is_multiple_of(3) {
                return Err(Invalid);
            }
            let mirror = matrix.determinant() < 0.;
            for t in indices.as_chunks::<3>().0 {
                out.face(if mirror {
                    [t[0], t[2], t[1]]
                } else {
                    [t[0], t[1], t[2]]
                })?;
            }
            Ok(())
        }
    }
}
