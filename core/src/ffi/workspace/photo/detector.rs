//! Single-person CPU detector for Irism's Android preview.
//! Only the two fixed, pruned OpenCV Zoo graphs are accepted. The APK
//! extractor checks SHA-256. Validate the bytes again before any inference.
use std::{fs::File, io::Read, path::Path};

struct Plane {
    h: usize,
    w: usize,
    c: usize,
    data: Vec<f32>,
}
impl Plane {
    fn pixel(&self, y: usize, x: usize) -> &[f32] {
        let start = (y * self.w + x) * self.c;
        &self.data[start..start + self.c]
    }
}

struct Op {
    kind: usize,
    from: Vec<usize>,
    shape: [usize; 3],
    kernel: usize,
    stride: usize,
    pad: [usize; 2],
    weights: Vec<f32>,
}
struct Graph {
    side: usize,
    ops: Vec<Op>,
    outputs: [usize; 2],
    uses: Vec<usize>,
}

fn floats(bytes: &[u8]) -> Vec<f32> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|v| f32::from_le_bytes(*v))
        .collect()
}

impl Graph {
    fn load(dir: &Path, detector: bool) -> Option<Self> {
        let (name, len, crc, side, n) = if detector {
            ("detector.bin", 11867904, 0x4e401e31, 224, 138)
        } else {
            ("landmarks.bin", 4974648, 0x7e5ae59b, 256, 133)
        };
        let mut file = File::open(dir.join(name)).ok()?;
        if file.metadata().ok()?.len() != len as u64 {
            return None;
        }
        let mut buffer = vec![0; len];
        file.read_exact(&mut buffer).ok()?;
        if crc32fast::hash(&buffer) != crc {
            return None;
        }
        let mut src = buffer.strip_prefix(b"IRPHOTO1")?;
        let read =
            |p: &mut &[u8]| Some(u32::from_le_bytes(p.split_off(..4)?.try_into().ok()?) as usize);
        if read(&mut src)? != side || read(&mut src)? != n {
            return None;
        }
        let outputs = [read(&mut src)?, read(&mut src)?];
        let mut uses = vec![0; n + 1];
        let mut ops = Vec::with_capacity(n);
        for idx in 1..=n {
            let kind = read(&mut src)?;
            let mut from = vec![read(&mut src)?, read(&mut src)?, read(&mut src)?];
            from.truncate(match kind {
                4 => 2,
                5 => 3,
                _ => 1,
            });
            for &k in &from {
                if k >= idx {
                    return None;
                }
                uses[k] += 1;
            }
            let shape = [read(&mut src)?, read(&mut src)?, read(&mut src)?];
            let kernel = read(&mut src)?;
            let stride = read(&mut src)?;
            let pad = [read(&mut src)?, read(&mut src)?];
            let size = read(&mut src)?;
            if shape.contains(&0)
                || shape.iter().any(|&v| v > 4096)
                || shape.iter().product::<usize>() > 2_000_000
                || kernel > 5
                || stride > 2
                || pad.iter().any(|&v| v > 3)
            {
                return None;
            }
            let weights = floats(src.split_off(..size.checked_mul(4)?)?);
            ops.push(Op {
                kind,
                from,
                shape,
                kernel,
                stride,
                pad,
                weights,
            });
        }
        if !src.is_empty() || outputs[0] == outputs[1] || outputs.iter().any(|&i| i == 0 || i > n) {
            return None;
        }
        for k in outputs {
            uses[k] += 1;
        }
        Some(Self {
            side,
            ops,
            outputs,
            uses,
        })
    }
    fn run(&self, x: Vec<f32>) -> Option<[Vec<f32>; 2]> {
        if x.len() != self.side * self.side * 3 {
            return None;
        }
        let mut uses = self.uses.clone();
        let mut values = Vec::<Option<Plane>>::with_capacity(uses.len());
        values.push(Some(Plane {
            h: self.side,
            w: self.side,
            c: 3,
            data: x,
        }));
        for op in &self.ops {
            let result = op.execute(&values)?;
            values.push(Some(result));
            for &i in &op.from {
                uses[i] -= 1;
                if uses[i] == 0 {
                    values[i] = None;
                }
            }
        }
        let [a, b] = self.outputs;
        Some([values[a].take()?.data, values[b].take()?.data])
    }
}

fn sigmoid(value: f32) -> f32 {
    1. / (1. + (-value).exp())
}

impl Op {
    fn execute(&self, values: &[Option<Plane>]) -> Option<Plane> {
        let x = values[self.from[0]].as_ref()?;
        let [h, w, c] = self.shape;
        let mut data = vec![0f32; h * w * c];
        match self.kind {
            0 | 1 => self.conv(x, &mut data)?,
            2 | 3 | 10 => {
                if data.len() != x.data.len() {
                    return None;
                }
                let high = if self.kind == 2 { 6. } else { f32::INFINITY };
                for (v, &a) in data.iter_mut().zip(&x.data) {
                    *v = if self.kind == 10 {
                        sigmoid(a)
                    } else {
                        a.clamp(0., high)
                    }
                }
            }
            4 => {
                let y = values[self.from[1]].as_ref()?;
                if data.len() != x.data.len() || data.len() != y.data.len() {
                    return None;
                }
                for ((v, &a), &b) in data.iter_mut().zip(&x.data).zip(&y.data) {
                    *v = a + b;
                }
            }
            5 => {
                let mut at = 0;
                for &i in &self.from {
                    let v = &values[i].as_ref()?.data;
                    data.get_mut(at..at + v.len())?.copy_from_slice(v);
                    at += v.len();
                }
                if at != data.len() {
                    return None;
                }
            }
            6 => {
                if c != x.c || h != x.h + 2 || w != x.w + 2 {
                    return None;
                }
                for (y, row) in x.data.chunks_exact(x.w * c).enumerate() {
                    let at = ((y + 1) * w + 1) * c;
                    data[at..at + row.len()].copy_from_slice(row);
                }
            }
            7 => {
                if c != x.c || h != x.h * 2 || w != x.w * 2 {
                    return None;
                }
                for (i, dst) in data.chunks_exact_mut(c).enumerate() {
                    let (y, j) = (i / w, i % w);
                    let (a, b) = (y / 2, j / 2);
                    let u = if j % 2 == 0 {
                        b.saturating_sub(1)
                    } else {
                        (b + 1).min(x.w - 1)
                    };
                    let v = if y % 2 == 0 {
                        a.saturating_sub(1)
                    } else {
                        (a + 1).min(x.h - 1)
                    };
                    let (tl, tr, bl, br) =
                        (x.pixel(a, b), x.pixel(a, u), x.pixel(v, b), x.pixel(v, u));
                    for k in 0..c {
                        dst[k] = 0.75 * (0.75 * tl[k] + 0.25 * tr[k])
                            + 0.25 * (0.75 * bl[k] + 0.25 * br[k]);
                    }
                }
            }
            8 => {
                if x.c != c * 4 || h != x.h * 2 || w != x.w * 2 {
                    return None;
                }
                // DCR: four contiguous output-channel runs per parent pixel.
                for (i, dst) in data.chunks_exact_mut(c).enumerate() {
                    let (y, j) = (i / w, i % w);
                    let offset = ((y % 2) * 2 + j % 2) * c;
                    dst.copy_from_slice(&x.pixel(y / 2, j / 2)[offset..offset + c]);
                }
            }
            9 => {
                if c != x.c || h * 2 != x.h || w * 2 != x.w {
                    return None;
                }
                for (i, dst) in data.chunks_exact_mut(c).enumerate() {
                    let (a, b) = (2 * (i / w), 2 * (i % w));
                    dst.fill(f32::NEG_INFINITY);
                    for y in a..a + 2 {
                        for j in b..b + 2 {
                            for (v, &value) in dst.iter_mut().zip(x.pixel(y, j)) {
                                *v = v.max(value);
                            }
                        }
                    }
                }
            }
            _ => return None,
        }
        Some(Plane { h, w, c, data })
    }

    fn conv(&self, x: &Plane, out: &mut [f32]) -> Option<()> {
        let [_, w, c] = self.shape;
        let depthwise = self.kind == 1;
        if depthwise && c != x.c {
            return None;
        }
        let block = if depthwise { c } else { x.c * c };
        let k = self.kernel;
        if self.weights.len() != c + block * k * k {
            return None;
        }
        let (bias, weights) = self.weights.split_at(c);
        for (pixel, dst) in out.chunks_exact_mut(c).enumerate() {
            dst.copy_from_slice(bias);
            let base_y = (pixel / w) * self.stride;
            let base_x = (pixel % w) * self.stride;
            for v in 0..k {
                let y = (base_y + v).wrapping_sub(self.pad[0]);
                if y >= x.h {
                    continue;
                }
                for u in 0..k {
                    let j = (base_x + u).wrapping_sub(self.pad[1]);
                    if j >= x.w {
                        continue;
                    }
                    let rgb = x.pixel(y, j);
                    let at = (v * k + u) * block;
                    let filter = &weights[at..at + block];
                    if depthwise {
                        for ((value, &a), &b) in dst.iter_mut().zip(rgb).zip(filter) {
                            *value += a * b;
                        }
                    } else {
                        // HWIO layout keeps the output dimension contiguous
                        // for vectorization on both AArch64 and x86_64.
                        for (&a, row) in rgb.iter().zip(filter.chunks_exact(c)) {
                            for (value, &b) in dst.iter_mut().zip(row) {
                                *value += a * b;
                            }
                        }
                    }
                }
            }
        }
        Some(())
    }
}

struct Photo<'a> {
    rgba: &'a [u8],
    w: usize,
    h: usize,
}
impl Photo<'_> {
    // Pixel centres have integer coordinates here. Crop sampling uses zero
    // padding, while the detector's resizer replicates its window edges.
    fn sample(&self, x: f32, y: f32) -> [f32; 3] {
        let (u, v) = (x.floor(), y.floor());
        let (dx, dy) = (x - u, y - v);
        let mut rgb = [0.; 3];
        for (i, wx) in [(u, 1. - dx), (u + 1., dx)] {
            if i < 0. || i >= self.w as f32 {
                continue;
            }
            for (j, wy) in [(v, 1. - dy), (v + 1., dy)] {
                if j < 0. || j >= self.h as f32 {
                    continue;
                }
                let offset = (j as usize * self.w + i as usize) * 4;
                for k in 0..3 {
                    rgb[k] += self.rgba[offset + k] as f32 * (wx * wy / 255.);
                }
            }
        }
        rgb
    }

    fn windows(&self, detector: &Graph, rect: [usize; 4], limit: f32) -> Option<Vec<Roi>> {
        let [ox, oy, w, h] = rect;
        let resize = |n: usize| ((n * 224) / w.max(h)).max(1);
        let (rw, rh) = (resize(w), resize(h));
        let (left, top) = ((224 - rw) / 2, (224 - rh) / 2);
        let (sx, sy) = (w as f32 / rw as f32, h as f32 / rh as f32);
        let mut input = vec![0.; 224 * 224 * 3];
        for y in 0..rh {
            let py = oy as f32 + ((y as f32 + 0.5) * sy - 0.5).clamp(0., (h - 1) as f32);
            for x in 0..rw {
                let px = ox as f32 + ((x as f32 + 0.5) * sx - 0.5).clamp(0., (w - 1) as f32);
                let rgb = self.sample(px, py);
                let at = ((top + y) * 224 + left + x) * 3;
                for k in 0..3 {
                    input[at + k] = 2. * rgb[k] - 1.;
                }
            }
        }
        let [delta, scores] = detector.run(input)?;
        if scores.len() != 2254 || delta.len() != 2254 * 12 {
            return None;
        }
        let mut candidates = Vec::new();
        for (i, (&logit, d)) in scores.iter().zip(delta.chunks_exact(12)).enumerate() {
            let score = sigmoid(logit);
            if !score.is_finite()
                || score < limit
                || d[2] <= 0.
                || d[3] <= 0.
                || !d.iter().all(|p| p.is_finite())
            {
                continue;
            }
            let (n, index) = if i < 1568 {
                (28, i / 2)
            } else if i < 1960 {
                (14, (i - 1568) / 2)
            } else {
                (7, (i - 1960) / 6)
            };
            let ax = (index % n) as f32;
            let ay = (index / n) as f32;
            let ax = (ax + 0.5) * (224 / n) as f32 - left as f32;
            let ay = (ay + 0.5) * (224 / n) as f32 - top as f32;
            let point = |k: usize| {
                [
                    (ax + d[k]) * sx + ox as f32,
                    (ay + d[k + 1]) * sy + oy as f32,
                ]
            };
            let hip = point(4);
            let head = point(6);
            let vx = head[0] - hip[0];
            let vy = head[1] - hip[1];
            let r = vx.hypot(vy);
            if r > 5. && r < 3. * self.h.max(self.w) as f32 {
                candidates.push(Roi {
                    hip,
                    score,
                    vx,
                    vy,
                    r,
                });
            }
        }
        candidates.sort_by(|a, b| b.score.total_cmp(&a.score));
        let mut unique = Vec::new();
        for roi in candidates {
            if unique.iter().any(|other: &Roi| {
                (other.hip[0] - roi.hip[0]).hypot(other.hip[1] - roi.hip[1]) < 0.22 * roi.r
            }) {
                continue;
            }
            unique.push(roi);
            if unique.len() == 3 {
                break;
            }
        }
        Some(unique)
    }
    fn landmarks(&self, model: &Graph, roi: Roi) -> Option<[[f32; 2]; 33]> {
        let mut crop = Vec::with_capacity(256 * 256 * 3);
        for y in 0..256 {
            for x in 0..256 {
                let [u, v] = roi.map(x as f32 + 0.5, y as f32 + 0.5);
                crop.extend_from_slice(&self.sample(u - 0.5, v - 0.5));
            }
        }
        let [xy, score] = model.run(crop)?;
        if xy.len() != 195
            || !(0.5..=1.).contains(score.first()?)
            || !xy.iter().all(|x| x.is_finite())
        {
            return None;
        }
        // Reject partial bodies instead of filling in missing limbs.
        let reliable = |i: usize| sigmoid(xy[i * 5 + 3]).min(sigmoid(xy[i * 5 + 4])) >= 0.35;
        if ![11, 12, 23, 24].into_iter().all(reliable)
            || [0, 13, 14, 15, 16, 25, 26, 27, 28]
                .into_iter()
                .filter(|&i| reliable(i))
                .count()
                < 6
        {
            return None;
        }
        Some(std::array::from_fn(|i| {
            let [x, y] = roi.map(xy[5 * i], xy[5 * i + 1]);
            [x / self.w as f32, y / self.h as f32]
        }))
    }
}

struct Roi {
    hip: [f32; 2],
    score: f32,
    vx: f32,
    vy: f32,
    r: f32,
}
impl Roi {
    fn map(&self, x: f32, y: f32) -> [f32; 2] {
        let (x, y) = ((x - 128.) / 128., (y - 128.) / 128.);
        [
            self.hip[0] - self.vy * x - self.vx * y,
            self.hip[1] + self.vx * x - self.vy * y,
        ]
    }
}

fn rig(p: [[f32; 2]; 33], w: usize, h: usize) -> Option<[[f32; 2]; 20]> {
    let mix =
        |a: [f32; 2], b: [f32; 2], f: f32| [a[0] + f * (b[0] - a[0]), a[1] + f * (b[1] - a[1])];
    let hips = mix(p[23], p[24], 0.5);
    let shoulders = mix(p[11], p[12], 0.5);
    let head = mix(mix(p[7], p[8], 0.5), p[0], 0.3);
    let mut joints = [
        hips,
        mix(hips, shoulders, 0.78),
        mix(shoulders, head, 0.25),
        head,
        p[12],
        p[14],
        p[16],
        mix(p[18], p[20], 0.5),
        p[11],
        p[13],
        p[15],
        mix(p[17], p[19], 0.5),
        p[24],
        p[26],
        p[28],
        p[32],
        p[23],
        p[25],
        p[27],
        p[31],
    ];
    for pos in joints.iter_mut().flatten() {
        if !(-0.03..=1.03).contains(pos) {
            return None;
        }
        *pos = pos.clamp(0., 1.);
    }
    for (i, parent) in [
        0usize, 1, 2, 1, 4, 5, 6, 1, 8, 9, 10, 0, 12, 13, 14, 0, 16, 17, 18,
    ]
    .into_iter()
    .enumerate()
    {
        let [x, y] = joints[i + 1];
        let [u, v] = joints[parent];
        if ((x - u) * w as f32).hypot((y - v) * h as f32) < 0.5 {
            return None;
        }
    }
    Some(joints)
}

pub(super) fn detect(dir: &Path, rgba: &[u8], w: usize, h: usize) -> Option<[[f32; 2]; 20]> {
    if !(32..=1440).contains(&w) || !(32..=1440).contains(&h) || rgba.len() != w * h * 4 {
        return None;
    }
    let mut low = [255u8; 3];
    let mut high = [0u8; 3];
    for p in rgba.chunks_exact(4) {
        for k in 0..3 {
            low[k] = low[k].min(p[k]);
            high[k] = high[k].max(p[k]);
        }
    }
    if (0..3).all(|k| high[k] - low[k] < 3) {
        return None;
    }
    let image = Photo { rgba, w, h };
    let detector = Graph::load(dir, true)?;
    let mut pose = None;
    let mut attempts = 0;
    let mut try_roi = |roi: Roi| {
        attempts += 1;
        if attempts > 6 {
            return None;
        }
        if pose.is_none() {
            pose = Some(Graph::load(dir, false)?);
        }
        rig(image.landmarks(pose.as_ref()?, roi)?, w, h)
    };
    for roi in image.windows(&detector, [0, 0, w, h], 0.5)? {
        if let Some(points) = try_roi(roi) {
            return Some(points);
        }
    }
    // A single reviewed person is requested. Only search overlapping
    // windows if the whole-frame pass yielded no complete skeleton.
    if w.max(h) >= 320 {
        let side = w.max(h).div_ceil(2);
        let spans = |n: usize| {
            if n * 10 <= side * 11 {
                vec![(0, n)]
            } else {
                vec![((n - side) / 2, side), (0, side), (n - side, side)]
            }
        };
        let mut rois = Vec::new();
        for (y, hh) in spans(h) {
            for (x, ww) in spans(w) {
                rois.extend(image.windows(&detector, [x, y, ww, hh], 0.6)?);
            }
        }
        rois.sort_by(|a, b| b.score.total_cmp(&a.score));
        for roi in rois {
            if let Some(points) = try_roi(roi) {
                return Some(points);
            }
        }
    }
    None
}
