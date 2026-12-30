//! Render delivery pixels in tile-high bands. A very tall page needs just
//! one band, a few scanlines, and the piece currently being encoded.
use super::*;

pub(super) struct Rows<'a> {
    page: &'a Page,
    rect: [usize; 4],
    selection: Option<&'a Selection>,
    transparent: bool,
    tile: Vec<u8>,
    band: Vec<u8>,
    start: usize,
    end: usize,
}

impl<'a> Rows<'a> {
    pub(super) fn new(plan: &'a DeliveryPlan, sheet: &DeliverySheet) -> Self {
        Self {
            page: plan.doc.sheet(sheet.index).unwrap(),
            rect: sheet.source,
            selection: plan.options.selection.as_ref(),
            transparent: matches!(
                plan.options.mode,
                DeliveryMode::Images {
                    transparent: true,
                    ..
                }
            ),
            tile: vec![0; BYTES],
            band: Vec::new(),
            start: 0,
            end: 0,
        }
    }
    fn width(&self) -> usize {
        self.rect[2] - self.rect[0]
    }
    fn height(&self) -> usize {
        self.rect[3] - self.rect[1]
    }
    pub(super) fn band(&mut self, y: usize) -> &[u8] {
        let [x0, y0, x1, y1] = self.rect;
        let stride = self.width() * 4;
        if y >= self.end || y < self.start {
            self.start = y;
            let top = y0 + y;
            let bottom = ((top / SIDE + 1) * SIDE).min(y1);
            self.end = bottom - y0;
            self.band.resize((bottom - top) * stride, 0);
            let paper = (!self.transparent).then_some([255; 3]);
            for col in x0 / SIDE..x1.div_ceil(SIDE) {
                let k = (top / SIDE * self.page.cols() + col) as u32;
                self.page.compose(k, &mut self.tile, paper, View::EXPORT);
                let left = (col * SIDE).max(x0);
                let size = ((col * SIDE + SIDE).min(x1) - left) * 4;
                for row in top..bottom {
                    let start = (row - top) * stride + (left - x0) * 4;
                    let source = ((row % SIDE) * SIDE + left % SIDE) * 4;
                    self.band[start..start + size]
                        .copy_from_slice(&self.tile[source..source + size]);
                }
            }
            if let Some(sel) = self.selection {
                for (j, row) in self.band.chunks_exact_mut(stride).enumerate() {
                    for (i, p) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        let alpha = sel.sample(i + x0, j + top);
                        if self.transparent {
                            p[3] = mul(p[3], alpha);
                            if p[3] == 0 {
                                *p = [0; 4];
                            }
                        } else {
                            for c in &mut p[..3] {
                                *c = mix(255, *c, alpha);
                            }
                        }
                    }
                }
            }
        }
        &self.band[(y - self.start) * stride..]
    }
    fn row(&mut self, y: usize) -> &[u8] {
        let stride = self.width() * 4;
        &self.band(y)[..stride]
    }
}

/// Integer area coverage for reduction, centre-aligned linear interpolation
/// for enlargement. Offsets are in whole-page coordinates, never slice-local.
#[derive(Clone, Copy)]
struct Kernel {
    first: usize,
    end: usize,
    left: usize,
    right: usize,
    scale: usize,
}
impl Kernel {
    fn at(pos: usize, src: usize, dst: usize) -> Self {
        let (left, right, scale) = if src >= dst {
            (pos * src, (pos + 1) * src, dst)
        } else {
            let unit = 2 * dst;
            let left = ((2 * pos + 1) * src)
                .saturating_sub(dst)
                .min((src - 1) * unit);
            (left, left + unit, unit)
        };
        Self {
            first: left / scale,
            end: right.div_ceil(scale),
            left,
            right,
            scale,
        }
    }
    fn samples(self) -> impl Iterator<Item = (usize, u32)> {
        (self.first..self.end).map(move |i| {
            let overlap = self.right.min((i + 1) * self.scale) - self.left.max(i * self.scale);
            (i, overlap as u32)
        })
    }
    fn total(self) -> u32 {
        (self.right - self.left) as u32
    }
}

struct StripScaler {
    x: Vec<Kernel>,
    row: Vec<[u8; 3]>,
    cached: Option<usize>,
    acc: Vec<[u32; 3]>,
}
impl StripScaler {
    fn new(src: usize, dst: usize) -> Self {
        Self {
            x: (0..dst).map(|i| Kernel::at(i, src, dst)).collect(),
            row: vec![[0; 3]; dst],
            cached: None,
            acc: vec![[0; 3]; dst],
        }
    }
    fn line(&mut self, rows: &mut Rows<'_>, y: usize, height: usize, out: &mut [u8]) {
        if self.x.len() == rows.width() && rows.height() == height {
            out.copy_from_slice(rows.row(y));
            return;
        }
        let kernel = Kernel::at(y, rows.height(), height);
        self.acc.fill([0; 3]);
        for (sy, weight) in kernel.samples() {
            if self.cached != Some(sy) {
                let src = rows.row(sy).as_chunks::<4>().0;
                for (&x, dest) in self.x.iter().zip(&mut self.row) {
                    let mut sum = [0; 3];
                    for (i, w) in x.samples() {
                        for c in 0..3 {
                            sum[c] += src[i][c] as u32 * w;
                        }
                    }
                    *dest = sum.map(|v| ((v + x.total() / 2) / x.total()) as u8);
                }
                self.cached = Some(sy);
            }
            for (acc, pixel) in self.acc.iter_mut().zip(&self.row) {
                for c in 0..3 {
                    acc[c] += pixel[c] as u32 * weight;
                }
            }
        }
        for (pix, acc) in out.as_chunks_mut::<4>().0.iter_mut().zip(&self.acc) {
            pix[..3]
                .copy_from_slice(&acc.map(|v| ((v + kernel.total() / 2) / kernel.total()) as u8));
            pix[3] = 255;
        }
    }
}
impl DeliveryPlan {
    pub(super) fn render_images(
        &self,
        check: &mut impl FnMut(usize) -> io::Result<()>,
        mut emit: impl FnMut(&[u8]) -> io::Result<()>,
    ) -> io::Result<()> {
        let mut done = 0;
        for index in 0..self.sheets.len() * self.comp_names.len().max(1) {
            let sheet = &self.sheets[index % self.sheets.len()];
            let copy;
            let mut rows = Rows::new(self, sheet);
            if let Some(name) = self.comp_names.get(index / self.sheets.len()) {
                check(done)?;
                copy = self.comp_page(sheet.index, name);
                rows.page = &copy;
            }
            let (w, h) = (sheet.width, sheet.height);
            match self.options.mode {
                DeliveryMode::Pdf { .. } => unreachable!(),
                DeliveryMode::Images {
                    format,
                    transparent,
                } => {
                    let pad = sheet.border;
                    let mut pixels = vec![if transparent { 0 } else { 255 }; w * h * 4];
                    for y in 0..rows.height() {
                        if y % SIDE == 0 {
                            check(done)?;
                        }
                        let start = ((y + pad) * w + pad) * 4;
                        pixels[start..start + rows.width() * 4].copy_from_slice(rows.row(y));
                    }
                    emit(&self.doc.raster_pixels(w, h, pixels, format)?)?;
                    done += 1;
                }
                DeliveryMode::Webtoon { format, height, .. } => {
                    let mut scaler = StripScaler::new(rows.width(), w);
                    for top in (0..h).step_by(height) {
                        let part = height.min(h - top);
                        let mut pixels = vec![0; w * part * 4];
                        for (i, row) in pixels.chunks_exact_mut(w * 4).enumerate() {
                            if i % SIDE == 0 {
                                check(done)?;
                            }
                            scaler.line(&mut rows, top + i, h, row);
                        }
                        emit(&self.doc.raster_pixels(w, part, pixels, format)?)?;
                        done += 1;
                    }
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct PageThumbnail {
    pub width: usize,
    pub height: usize,
    /// Opaque sRGB bytes. Helpers and proof overlays are excluded.
    pub rgba: Vec<u8>,
}

impl Snapshot {
    /// Sparse box average. Empty tiles contribute paper white to the average
    /// without allocating a page-sized image or visiting empty scanlines.
    pub fn page_thumbnail(&self, index: usize, size: usize) -> io::Result<PageThumbnail> {
        let page = self.sheet(index).ok_or(io::ErrorKind::InvalidInput)?;
        if !(1..=512).contains(&size) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let longest = page.w.max(page.h);
        let fit = |n: usize| ((n * size.min(longest) + longest / 2) / longest).max(1);
        let (w, h) = (fit(page.w), fit(page.h));
        let keys: BTreeSet<_> = page
            .layers
            .iter()
            .filter(|l| !l.hidden && l.role == Role::Artwork && l.kind != Kind::Scene)
            .flat_map(|l| l.tiles.keys().copied())
            .collect();
        let mut sums = vec![[0u64; 3]; w * h];
        let mut tile = vec![0; BYTES];
        for key in keys {
            page.compose(key, &mut tile, Some([255; 3]), View::EXPORT);
            let left = key as usize % page.cols() * SIDE;
            let top = key as usize / page.cols() * SIDE;
            for (j, row) in tile
                .as_chunks::<{ 4 * SIDE }>()
                .0
                .iter()
                .take(page.h - top)
                .enumerate()
            {
                let dest = ((j + top) * h / page.h) * w;
                for (i, p) in row
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .take(page.w - left)
                    .enumerate()
                {
                    if *p == [255; 4] {
                        continue;
                    }
                    let s = &mut sums[dest + (i + left) * w / page.w];
                    for c in 0..3 {
                        s[c] += (255 - p[c]) as u64;
                    }
                }
            }
        }
        let mut rgba = vec![255; w * h * 4];
        let count = |i: usize, src: usize, dst: usize| {
            ((i + 1) * src).div_ceil(dst) - (i * src).div_ceil(dst)
        };
        for (i, p) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let area = (count(i % w, page.w, w) * count(i / w, page.h, h)) as u64;
            p[..3].copy_from_slice(&sums[i].map(|n| 255 - ((n + area / 2) / area) as u8));
        }
        if let Some(transform) = self.display_transform(false)? {
            transform.paint(&mut rgba)?;
        }
        Ok(PageThumbnail {
            width: w,
            height: h,
            rgba,
        })
    }
}
