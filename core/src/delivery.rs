//! Immutable, local publishing jobs. Validate the entire range (including the
//! last sheet and filename) before rendering or creating a destination.
use crate::*;
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
};

mod pdf;
mod comps;
pub(crate) use comps::LayerComps;
pub use comps::LayerCompError;
mod render;
pub use render::PageThumbnail;

const MAX_FILES: usize = 10_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeliveryMode {
    Pdf {
        cmyk: bool,
    },
    Images {
        format: Raster,
        transparent: bool,
    },
    /// Every page starts a new strip. The final piece is never stretched or padded.
    Webtoon {
        format: Raster,
        width: usize,
        height: usize,
    },
}
impl DeliveryMode {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Pdf { .. } => "pdf",
            Self::Images { format, .. } | Self::Webtoon { format, .. } => format.ext(),
        }
    }
    pub fn cmyk(self) -> bool {
        match self {
            Self::Pdf { cmyk } => cmyk,
            Self::Images { format, .. } | Self::Webtoon { format, .. } => format.print(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct DeliveryOptions {
    pub mode: DeliveryMode,
    /// Zero-based indices, in publication order.
    pub pages: Vec<usize>,
    /// Exact selection alpha, cropped to its bounds. Current page only.
    pub selection: Option<Selection>,
    /// Existing artwork outside the trim, per edge. In PDF it is retained
    /// and tagged. In raster pages it is cropped off before adding the margin.
    pub bleed_mm: f64,
    /// Extra paper outside the artwork, per edge. Neither inset applies to strips.
    pub margin_mm: f64,
    pub first: u32,
    pub digits: u8,
}
impl DeliveryOptions {
    pub fn new(mode: DeliveryMode, pages: Vec<usize>) -> Self {
        Self {
            mode,
            pages,
            selection: None,
            bleed_mm: 0.0,
            margin_mm: 0.0,
            first: 1,
            digits: 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryIssue {
    PageRange,
    Selection,
    Insets,
    Dimensions,
    Format,
    Numbering,
    TooManyFiles,
}

/// Inclusive page ranges are one-based. Reversed ranges preserve reading order.
/// Repeating a page is rejected so a typo cannot silently duplicate a sheet.
pub fn delivery_pages(input: &str, count: usize) -> Result<Vec<usize>, DeliveryIssue> {
    use DeliveryIssue::PageRange;
    if !(1..=MAX_PAGES).contains(&count) {
        return Err(PageRange);
    }
    if input.trim() == "*" {
        return Ok((0..count).collect());
    }
    let number = |s: &str| {
        s.trim()
            .parse::<usize>()
            .ok()
            .filter(|n| (1..=count).contains(n))
            .ok_or(PageRange)
    };
    let mut pages = Vec::new();
    let mut seen = BTreeSet::new();
    for part in input.split([',', '，', '、']) {
        let mut range = part.split(['-', '–', '－']);
        let mut n = number(range.next().ok_or(PageRange)?)?;
        let end = range.next().map(number).transpose()?.unwrap_or(n);
        if range.next().is_some() {
            return Err(PageRange);
        }
        loop {
            if !seen.insert(n) {
                return Err(PageRange);
            }
            pages.push(n - 1);
            if n == end {
                break;
            }
            if n < end {
                n += 1;
            } else {
                n -= 1;
            }
        }
    }
    Ok(pages)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeliverySheet {
    pub index: usize,
    /// Output pixels (before slicing). PDF dimensions exclude extra paper.
    pub width: usize,
    pub height: usize,
    pub pieces: usize,
    source: [usize; 4],
    border: usize,
}

/// The snapshot and validated settings stay paired while a worker renders.
pub struct DeliveryPlan {
    comp_names: Vec<String>,
    doc: Snapshot,
    options: DeliveryOptions,
    sheets: Vec<DeliverySheet>,
    outputs: usize,
}
impl Snapshot {
    pub fn plan_delivery(
        &self,
        mut options: DeliveryOptions,
    ) -> Result<DeliveryPlan, DeliveryIssue> {
        use DeliveryIssue::*;
        use DeliveryMode::*;
        let mut seen = BTreeSet::new();
        if options.pages.is_empty()
            || options.pages.len() > self.page_count()
            || options
                .pages
                .iter()
                .any(|&i| i >= self.page_count() || !seen.insert(i))
        {
            return Err(PageRange);
        }
        if options.selection.is_some() && options.pages != [self.page_index()] {
            return Err(Selection);
        }
        if ![options.bleed_mm, options.margin_mm]
            .iter()
            .all(|x| (0.0..=100.0).contains(x))
        {
            return Err(Insets);
        }
        let dpi = self.settings().dpi as f64;
        let bleed = options.bleed_mm * dpi / 25.4;
        let margin = options.margin_mm * dpi / 25.4;
        let mut sheets = Vec::with_capacity(options.pages.len());
        let mut outputs = 0;
        for &index in &options.pages {
            let page = self.sheet(index).ok_or(PageRange)?;
            let [x, y, r, b] = options
                .selection
                .as_ref()
                .map_or([0, 0, page.w, page.h], crate::Selection::bounds);
            if r > page.w || b > page.h || x >= r || y >= b {
                return Err(Selection);
            }
            let (w, h) = (r - x, b - y);
            if bleed * 2.0 >= w.min(h) as f64 {
                return Err(Insets);
            }
            let mut layout = DeliverySheet {
                index,
                width: w,
                height: h,
                pieces: 1,
                source: [x, y, r, b],
                border: 0,
            };
            let format = match options.mode {
                Pdf { .. } => None,
                Images {
                    format,
                    transparent,
                } => {
                    if transparent && (format.print() || format == Raster::Jpeg) {
                        return Err(Format);
                    }
                    let trim = bleed.round() as usize;
                    if trim * 2 >= w.min(h) {
                        return Err(Insets);
                    }
                    layout.source = [x + trim, y + trim, r - trim, b - trim];
                    layout.border = margin.round() as usize;
                    layout.width = w - trim * 2 + layout.border * 2;
                    layout.height = h - trim * 2 + layout.border * 2;
                    Some(format)
                }
                Webtoon {
                    format,
                    width,
                    height,
                } => {
                    if !matches!(format, Raster::Png | Raster::Jpeg | Raster::WebP) {
                        return Err(Format);
                    }
                    if bleed != 0.0 || margin != 0.0 {
                        return Err(Insets);
                    }
                    if !(1..=16_384).contains(&width) || !(1..=16_384).contains(&height) {
                        return Err(Dimensions);
                    }
                    // Compute once for the complete page so slices line up exactly.
                    layout.width = width;
                    layout.height = ((h * width + w / 2) / w).max(1);
                    if layout.height > MAX_DIM || width * layout.height > 4 * MAX_PIXELS {
                        return Err(Dimensions);
                    }
                    layout.pieces = layout.height.div_ceil(height);
                    Some(format)
                }
            };
            if let Some(format) = format {
                let max_side = match format {
                    Raster::Jpeg | Raster::CmykJpeg => 65_535,
                    Raster::WebP => 16_383,
                    _ => MAX_DIM,
                };
                let piece_h = match options.mode {
                    Webtoon { height, .. } => height.min(layout.height),
                    _ => layout.height,
                };
                if layout.width.max(piece_h) > max_side || !shape_ok(layout.width, piece_h) {
                    return Err(Dimensions);
                }
            }
            outputs += layout.pieces;
            if outputs > MAX_FILES {
                return Err(TooManyFiles);
            }
            sheets.push(layout);
        }
        if matches!(options.mode, Pdf { .. }) {
            outputs = 1;
        } else {
            let last = options
                .first
                .checked_add(outputs as u32 - 1)
                .ok_or(Numbering)?;
            if last > 999_999_999 || !(1..=9).contains(&options.digits) {
                return Err(Numbering);
            }
            options.digits = options.digits.max(last.to_string().len() as u8);
        }
        Ok(DeliveryPlan {
            comp_names: Vec::new(),
            doc: self.clone(),
            options,
            sheets,
            outputs,
        })
    }
}

impl DeliveryPlan {
    pub fn sheets(&self) -> &[DeliverySheet] {
        &self.sheets
    }
    pub fn options(&self) -> &DeliveryOptions {
        &self.options
    }
    /// Stream each rendered variant into a new ZIP. Never expose incomplete
    /// output or permit layer names to introduce directories.
    pub fn publish_variant_zip(&self,path:&Path)->io::Result<()>{
        if self.comp_names.is_empty() || path.exists() {return Err(conflict(path));}
        let names=self.output_paths(Path::new("Irism.png"))?;
        let (stage,mut file)=Staged::new(path)?;
        let mut archive=zip::ZipWriter::new(&mut file);
        let mut index=0;
        self.render_images(&mut |_|Ok(()),|buf|{
            let name=names.get(index).and_then(|p|p.file_name()).and_then(|s|s.to_str()).ok_or(io::ErrorKind::InvalidData)?;
            archive.start_file(name,zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored)).map_err(io::Error::other)?;
            archive.write_all(buf)?;
            index+=1;
            Ok(())
        })?;
        if index!=self.outputs{return Err(io::ErrorKind::UnexpectedEof.into());}
        archive.finish().map_err(io::Error::other)?;
        file.flush()?;
        file.get_ref().sync_all()?;
        drop(file);
        stage.commit(path)
    }
    pub fn file_count(&self) -> usize {
        self.outputs
    }
    pub fn steps(&self) -> usize {
        self.outputs.max(self.sheets.len())
    }
    pub fn output_paths(&self, base: &Path) -> io::Result<Vec<PathBuf>> {
        let ext = self.options.mode.extension();
        if !base
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case(ext))
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if matches!(self.options.mode, DeliveryMode::Pdf { .. }) {
            return Ok(vec![base.to_path_buf()]);
        }
        let stem = base.file_stem().ok_or(io::ErrorKind::InvalidInput)?;
        if !self.comp_names.is_empty() {
            return Ok(self.comp_paths(base, stem));
        }
        let digits = self.options.digits as usize;
        Ok((0..self.outputs)
            .map(|i| {
                let mut name = stem.to_owned();
                let number = self.options.first + i as u32;
                name.push(format!("_{number:0digits$}.{ext}"));
                base.with_file_name(name)
            })
            .collect())
    }

    /// Report completed steps. Returning false cancels work before committing.
    /// Stage the entire set before publishing, never truncate existing files,
    /// and recheck exclusivity at publication (including a late name conflict).
    pub fn publish(
        &self,
        base: &Path,
        mut progress: impl FnMut(usize, usize) -> bool,
    ) -> io::Result<Vec<PathBuf>> {
        let paths = self.output_paths(base)?;
        for path in &paths {
            if path.try_exists()? {
                return Err(conflict(path));
            }
        }
        let mut check = |step| {
            if progress(step, self.steps()) {
                Ok(())
            } else {
                Err(io::ErrorKind::Interrupted.into())
            }
        };
        let mut staged = Vec::with_capacity(paths.len());
        check(0)?;
        if let DeliveryMode::Pdf { cmyk } = self.options.mode {
            let (temp, mut file) = Staged::new(base)?;
            self.write_pdf(&mut file, cmyk, &mut check)?;
            file.flush()?;
            file.get_ref().sync_all()?;
            staged.push(temp);
        } else {
            self.render_images(&mut check, |bytes| {
                let (temp, mut file) = Staged::new(base)?;
                file.write_all(bytes)?;
                file.flush()?;
                file.get_ref().sync_all()?;
                staged.push(temp);
                Ok(())
            })?;
        }
        check(self.steps())?;
        for path in &paths {
            if path.try_exists()? {
                return Err(conflict(path));
            }
        }
        for (tmp, path) in staged.iter().zip(&paths) {
            tmp.commit(path)?;
        }
        Ok(paths)
    }
}

fn conflict(path: &Path) -> io::Error {
    io::Error::new(io::ErrorKind::AlreadyExists, path.display().to_string())
}

pub(crate) struct Staged(PathBuf);
impl Staged {
    pub(crate) fn new(base: &Path) -> io::Result<(Self, BufWriter<File>)> {
        let path = base.with_file_name(format!(".irism-{:032x}.part", fresh_id()));
        let file = File::create_new(&path)?;
        Ok((Self(path), BufWriter::new(file)))
    }
    pub(crate) fn commit(&self, path: &Path) -> io::Result<()> {
        // Hard links publish complete files without an overwrite race. Removable
        // volumes without hard links still get exclusive create semantics.
        match fs::hard_link(&self.0, path) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Err(conflict(path)),
            Err(_) => (),
        }
        let mut input = File::open(&self.0)?;
        let mut file = File::create_new(path)?;
        let result = io::copy(&mut input, &mut file).and_then(|_| file.sync_all());
        drop(file);
        if result.is_err() {
            let _ = fs::remove_file(path);
        }
        result
    }
}
impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
