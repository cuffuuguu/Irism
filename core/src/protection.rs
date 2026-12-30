//! Optional, public attribution on a flattened copy. CRC detects accidental
//! damage only. Anyone can read, replace or remove the ID and the notice.
use crate::{ShowcaseOptions, Snapshot, model::shape_ok};
use std::{
    fs::File,
    io::{self, BufReader, Write},
    path::Path,
};

pub(crate) mod xmp;

pub const NO_TRAINING_NOTICE: &str = "Use for AI training is prohibited.";
const MAGIC: &[u8; 4] = b"IRI1";
const MAX_ID: usize = 32;
const OVERHEAD: usize = 4 + 1 + 4; // magic, length, CRC32

#[derive(Debug)]
pub enum PublicPngError {
    InvalidId,
    Capacity(usize),
    InvalidPath,
    Unsupported,
    Io(io::Error),
}
impl From<io::Error> for PublicPngError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct PublicPngInfo {
    pub author_id: Option<String>,
    /// An exact Irism text notice or an explicit PLUS prohibition of AI/ML
    /// training. Absence is not a grant of permission.
    pub no_training_notice: bool,
}

pub fn valid_author_id(id: &str) -> bool {
    (1..=MAX_ID).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}

impl Snapshot {
    /// Only the visible artwork of the current page is rendered. A new
    /// destination is required even if the source was itself an imported PNG.
    pub fn save_public_png(
        &self,
        path: &Path,
        id: &str,
        notice: bool,
    ) -> Result<(), PublicPngError> {
        if !valid_author_id(id) {
            return Err(PublicPngError::InvalidId);
        }
        check_public_path(path)?;
        self.showcase(&ShowcaseOptions {
            author_id: Some(id.to_owned()),
            no_training_notice: notice,
            ..Default::default()
        })?
        .save_png(path)
    }
}

pub(crate) fn check_public_path(path: &Path) -> Result<(), PublicPngError> {
    if !path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("png"))
        || path.components().any(
            |c| matches!(c, std::path::Component::Normal(s) if s.to_string_lossy().contains(':')),
        )
    {
        return Err(PublicPngError::InvalidPath);
    }
    Ok(())
}

pub(crate) fn embed_public_id(pixels: &mut [u8], id: &str) -> Result<(), PublicPngError> {
    let mut payload = MAGIC.to_vec();
    payload.push(id.len() as u8);
    payload.extend(id.as_bytes());
    payload.extend(crc32fast::hash(&payload).to_le_bytes());
    let mut opaque = pixels
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .filter(|p| p[3] == 255);
    for byte in &payload {
        for bit in 0..8 {
            let p = opaque
                .next()
                .ok_or(PublicPngError::Capacity(payload.len() * 8))?;
            p[2] = (p[2] & !1) | ((byte >> bit) & 1);
        }
    }
    Ok(())
}

pub(crate) fn write_public_copy(path: &Path, bytes: &[u8]) -> Result<(), PublicPngError> {
    let mut file = File::create_new(path)?;
    let result = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    if result.is_err() {
        let _ = std::fs::remove_file(path);
    }
    Ok(result?)
}

fn decode_id(data: &[u8], bits: usize) -> Option<String> {
    if bits < OVERHEAD * 8 || !data.starts_with(MAGIC) {
        return None;
    }
    let end = 5 + data[4] as usize;
    if (end + 4) * 8 > bits || crc32fast::hash(&data[..end]).to_le_bytes() != data[end..end + 4] {
        return None;
    }
    let id = std::str::from_utf8(&data[5..end]).ok()?;
    valid_author_id(id).then(|| id.to_owned())
}

/// Read rows in file order, without applying a display profile or opening a document.
pub fn read_public_png(path: &Path) -> Result<PublicPngInfo, PublicPngError> {
    use PublicPngError::Unsupported;
    let decoder = png::Decoder::new(BufReader::new(File::open(path)?));
    let mut reader = decoder.read_info().map_err(|_| Unsupported)?;
    let info = reader.info();
    if !shape_ok(info.width as usize, info.height as usize)
        || info.interlaced
        || info.animation_control.is_some()
        || info.bit_depth != png::BitDepth::Eight
        || !matches!(info.color_type, png::ColorType::Rgba | png::ColorType::Rgb)
    {
        return Err(Unsupported);
    }
    let channels = info.color_type.samples();
    let mut data = [0u8; OVERHEAD + MAX_ID];
    let mut bits = 0;
    while let Some(row) = reader.next_row().map_err(|_| Unsupported)? {
        for p in row.data().chunks_exact(channels) {
            if bits == data.len() * 8 {
                break;
            }
            if channels == 4 && p[3] != 255 {
                continue;
            }
            data[bits / 8] |= (p[2] & 1) << (bits % 8);
            bits += 1;
        }
    }
    reader.finish().map_err(|_| Unsupported)?;
    Ok(PublicPngInfo {
        author_id: decode_id(&data, bits),
        no_training_notice: reader
            .info()
            .uncompressed_latin1_text
            .iter()
            .any(|t| t.keyword == "Copyright" && t.text == NO_TRAINING_NOTICE)
            || xmp::has_notice(&reader.info().utf8_text),
    })
}
