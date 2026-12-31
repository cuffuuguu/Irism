//! Read only complete, plain Offscreen records in a local C2F material.
//! Unknown container layouts or ambiguous planes go through the existing
//! preview path. No file is opened here and no SQL from a material is run.
use super::*;
use csp_format::offscreen::{Attribute, Offscreen, PixelKind};

const MAX_CONTAINER: usize = 64 * MIB;
const MAX_ATTRIBUTE: usize = 8192;
const MAX_CELLS: usize = 32768;

fn varint(b: &[u8], pos: &mut usize) -> Option<usize> {
    let mut n = 0usize;
    // The allowed record sizes, serial types and IDs fit in four bytes.
    for _ in 0..4 {
        let v = *b.get(*pos)?;
        *pos += 1;
        n = (n << 7) | usize::from(v & 127);
        if v & 128 == 0 {
            return Some(n);
        }
    }
    None
}

struct Chunks<'a> {
    pages: &'a [u8],
    size: usize,
    budget: usize,
    used: std::collections::HashSet<usize>,
}

impl Chunks<'_> {
    // SQLite table leaf cells hold a local prefix followed by an optional
    // linked list of overflow pages. Read at most the declared payload.
    fn read(&mut self, first: &[u8], n: usize) -> Option<Vec<u8>> {
        self.budget = self.budget.checked_sub(n)?;
        let mut local = n;
        if n > self.size - 35 {
            let min = (self.size - 12) * 32 / 255 - 23;
            local = min + (n - min) % (self.size - 4);
            if local > self.size - 35 {
                local = min;
            }
        }
        let mut out = first.get(..local)?.to_vec();
        if local < n {
            let mut page = be(first, local)?;
            while out.len() < n {
                let k = page.checked_sub(1)?;
                if !self.used.insert(k) {
                    return None;
                }
                let off = k.checked_mul(self.size)?;
                let d = self.pages.get(off..off.checked_add(self.size)?)?;
                page = be(d, 0)?;
                out.extend_from_slice(&d[4..4 + (n - out.len()).min(self.size - 4)]);
            }
            if page != 0 {
                return None;
            }
        }
        Some(out)
    }
}

fn screen(attribute: &[u8], blocks: &[u8]) -> Option<Offscreen> {
    let a = Attribute::parse(attribute).ok()?;
    let p = a.parameter().ok()?;
    Mask::check(p.width as usize, p.height as usize).ok()?;
    let sizes = a.block_sizes()?;
    let n = p.block_count();
    if sizes.len() != n || n > 1024 || a.init_color()?.do_initialize {
        return None;
    }
    let valid = match p.kind() {
        PixelKind::Color => {
            p.alpha_row_bytes == 256
                && p.image_offset == 65536
                && p.image_row_bytes == 1024
                && p.pixel_bytes == 5
        }
        PixelKind::Gray => {
            p.alpha_row_bytes == 256
                && p.image_offset == 65536
                && p.image_row_bytes == 256
                && p.pixel_bytes == 2
        }
        PixelKind::Monochrome => {
            p.alpha_row_bytes == 32
                && p.image_offset == 8192
                && p.image_row_bytes == 32
                && p.pixel_bytes == 1
        }
        PixelKind::Alpha => {
            matches!(p.alpha_row_bytes, 32 | 256)
                && p.image_offset == 0
                && p.image_row_bytes == 0
                && p.pixel_bytes == 1
        }
        _ => false,
    };
    if !valid
        || p.channel_bytes != 1
        || p.alpha_pixel_bytes != 1
        || p.block_shift_x != 8
        || p.block_shift_y != 8
        || p.block_bytes().checked_mul(n)? > 128 * MIB
    {
        return None;
    }
    // Limit the parser to the declared block count and standard tail tables.
    let mut offset = 0usize;
    for &len in sizes {
        if len < 104
            || be(blocks, offset)? != len as usize
            || be(blocks, offset + 4)? != 19
            || !blocks
                .get(offset + 8..offset + 46)?
                .iter()
                .copied()
                .eq(b"BlockDataBeginChunk".iter().flat_map(|v| [0, *v]))
        {
            return None;
        }
        offset = offset.checked_add(len as usize)?;
    }
    if blocks.get(offset..)?.len() > 8 * n + 80 {
        return None;
    }
    // A .layer stores these records inline. The external CLIP record
    // decoder expects the same records prefixed by an eight-byte length.
    let mut payload = Vec::with_capacity(blocks.len() + 8);
    payload.extend_from_slice(&(blocks.len() as u64).to_be_bytes());
    payload.extend_from_slice(blocks);
    let image = Offscreen::parse(attribute, Some(&payload)).ok()?;
    let records = image.data.as_ref()?;
    if records.tables.len() > 2
        || records.tables.windows(2).any(|p| p[0].name == p[1].name)
        || !records.checksum_mismatches().is_empty()
        || records.tables.iter().any(|t| {
            !matches!(t.name.as_str(), "BlockStatus" | "BlockCheckSum")
                || t.values.len() != n
                || t.header != 12
        })
        || records.blocks.iter().enumerate().any(|(i, v)| {
            v.index as usize != i
                || v.width != 256
                || v.height != 256
                || v.raw_size as usize != p.block_bytes()
                || v.record_size() != sizes[i]
        })
    {
        return None;
    }
    Some(image)
}

fn images(pages: &[u8], size: usize) -> Option<[Offscreen; 3]> {
    if !pages.len().is_multiple_of(size) {
        return None;
    }
    let mut stream = Chunks {
        pages,
        size,
        budget: pages.len(),
        used: Default::default(),
    };
    let mut seen = 0;
    let mut found = [None, None, None];
    for page in pages.chunks_exact(size).filter(|p| p[0] == 0x0d) {
        let count = usize::from(u16::from_be_bytes([page[3], page[4]]));
        if count == 0 || 8 + count * 2 > size {
            continue;
        }
        seen += count;
        if seen > MAX_CELLS {
            return None;
        }
        for entry in page[8..8 + count * 2].chunks_exact(2) {
            let mut start = usize::from(u16::from_be_bytes([entry[0], entry[1]]));
            if start < 8 + count * 2 || start >= size {
                continue;
            }
            let Some(n) = varint(page, &mut start) else {
                continue;
            };
            let Some(id @ 1..=3) = varint(page, &mut start) else {
                continue;
            };
            let row = &page[start..];
            // Six columns: row ID alias, two integer fields, type, and
            // the Attribute and BlockData blobs. A zero may be serial type 8.
            if !matches!(row.get(1..5), Some([0, 1, 1 | 8, 1])) {
                continue;
            }
            let mut pos = 5;
            let Some(ty_attr) = varint(row, &mut pos) else {
                continue;
            };
            let Some(ty_data) = varint(row, &mut pos) else {
                continue;
            };
            if pos != usize::from(row[0])
                || ty_attr < 12
                || ty_data < 12
                || ty_attr % 2 != 0
                || ty_data % 2 != 0
            {
                continue;
            }
            let alen = (ty_attr - 12) / 2;
            let blen = (ty_data - 12) / 2;
            pos += 1;
            if row[3] == 1 {
                if row.get(pos) != Some(&0) {
                    continue;
                }
                pos += 1
            }
            if row.get(pos) != Some(&(if id == 1 { 2 } else { 3 })) {
                continue;
            }
            pos += 1;
            if pos + alen + blen != n
                || alen > MAX_ATTRIBUTE
                || be(row, pos) != Some(16)
                || be(row, pos + 16) != Some(9)
            {
                continue;
            }
            let payload = stream.read(row, n)?;
            let image = screen(&payload[pos..pos + alen], &payload[pos + alen..])?;
            if found[id - 1].replace(image).is_some() {
                return None;
            }
        }
    }
    let [a, b, c] = found;
    Some([a?, b?, c?])
}

pub(super) fn extract(data: &[u8], mode: Polarity) -> Option<Mask> {
    if data.len() < 68 + 1024
        || data.len() > MAX_CONTAINER
        || !data.starts_with(b"\x89C2F\r\n\x1a\n")
        || &data[12..16] != b"HEAD"
        || &data[24..28] != b"dATA"
        || &data[data.len() - 8..data.len() - 4] != b"TAIL"
    {
        return None;
    }
    let pages = &data[52..data.len() - 16];
    let mut sets = [1024, 4096]
        .into_iter()
        .filter_map(|size| images(pages, size));
    let [first, second, original] = sets.next()?;
    if sets.next().is_some() {
        return None;
    }
    let filled = |s: &Offscreen| {
        s.data
            .as_ref()
            .is_some_and(|d| d.blocks.iter().any(|b| b.zlib.is_some()))
    };
    // All three records must agree on one full-resolution material. In
    // older files the source omits one transparent border pixel per axis.
    let (a, b, c) = (first.parameter, second.parameter, original.parameter);
    if filled(&first)
        || filled(&second)
        || !filled(&original)
        || a.kind() != PixelKind::Color
        || b.kind() != c.kind()
        || (a.width, a.height) != (b.width, b.height)
        || !matches!(
            (
                b.width.checked_sub(c.width)?,
                b.height.checked_sub(c.height)?
            ),
            (0, 0) | (1, 1)
        )
    {
        return None;
    }
    let rgba = original.to_rgba().ok()?;
    let result = Mask::from_csp_rgba(
        c.width as usize,
        c.height as usize,
        &rgba.pixels,
        mode,
        c.kind(),
    )
    .ok()?;
    result.bytes().iter().any(|&v| v != 0).then_some(result)
}
