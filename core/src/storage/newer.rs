//! A future IRSP is identified by its shared envelope, never its extension.
//! Its payload is opaque to this reader. Do not parse or allocate its layers.
use super::*;
use std::fmt;

#[derive(Debug)]
struct NewerIrsp(u16);

impl fmt::Display for NewerIrsp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "IRSP{} requires a newer version of Irism", self.0)
    }
}
impl std::error::Error for NewerIrsp {}

/// Returns the format number only for a checked, newer IRSP envelope.
/// Unsupported import formats and corrupt projects are not update requests.
pub fn newer_irsp_version(error: &io::Error) -> Option<u16> {
    if error.kind() != ErrorKind::Unsupported {
        return None;
    }
    error.get_ref()?.downcast_ref::<NewerIrsp>().map(|v| v.0)
}

fn verify(mut input: impl Read, len: u64) -> io::Result<u16> {
    // The version is canonical unsigned decimal, so the magic can be
    // 8..=12 bytes long. All common field offsets are relative to its end.
    let mut head = [0u8; 52];
    if len < 57 {
        return Err(invalid());
    }
    input.read_exact(&mut head)?;
    let digits = head.strip_prefix(b"IRSP").ok_or_else(invalid)?;
    let n = digits.iter().take_while(|d| d.is_ascii_digit()).count();
    if !(1..=5).contains(&n) || digits[0] == b'0' || !digits[n..].starts_with(b"\0\r\n") {
        return Err(invalid());
    }
    let version = std::str::from_utf8(&digits[..n])
        .ok().and_then(|s| s.parse::<u16>().ok()).ok_or_else(invalid)?;
    let offset = 7 + n;
    if version <= 5 || len < (offset + 49) as u64 {
        return Err(invalid());
    }
    let fields = &head[offset..];
    let word = |i: usize| u32::from_le_bytes(fields[i..i + 4].try_into().unwrap());
    if word(0) == 0 || word(4) == 0 || word(12) >= word(8)
        || u64::from_le_bytes(fields[32..40].try_into().unwrap()) == u64::MAX
    {
        return Err(invalid());
    }
    let mut crc = crc32fast::Hasher::new();
    crc.update(&head);
    let mut rest = len - 4 - head.len() as u64;
    let mut buf = [0u8; 32 * 1024];
    while rest != 0 {
        let count = rest.min(buf.len() as u64) as usize;
        input.read_exact(&mut buf[..count])?;
        crc.update(&buf[..count]);
        rest -= count as u64;
    }
    let mut footer = [0; 4];
    input.read_exact(&mut footer)?;
    if crc.finalize().to_le_bytes() != footer || input.read(&mut buf[..1])? != 0 {
        return Err(invalid());
    }
    Ok(version)
}

pub(super) fn reject(prefix: &[u8], tail: impl Read, len: u64) -> io::Error {
    if !prefix.starts_with(b"IRSP") {
        return invalid();
    }
    match verify(prefix.chain(tail), len) {
        Ok(version) => io::Error::new(ErrorKind::Unsupported, NewerIrsp(version)),
        Err(e) if e.kind() == ErrorKind::UnexpectedEof => invalid(),
        Err(e) => e,
    }
}

// Check before rotating pending data. A future primary must not acquire a
// stale local .pending file, even when the pending slot was previously empty.
pub(super) fn guard(path: &Path) -> io::Result<()> {
    let mut file = match fs::File::open(path) {
        Ok(f) => f,
        // An unreadable/locked primary must still allow staging the current
        // recovery snapshot. preserve_primary checks the full file again
        // before promotion and refuses to replace an inaccessible target.
        Err(_) => return Ok(()),
    };
    let mut prefix = [0; 8];
    if let Err(e) = file.read_exact(&mut prefix) {
        if e.kind() != ErrorKind::UnexpectedEof {
            return Err(e);
        }
    }
    if prefix.starts_with(b"IRSP") && !signature(&prefix) {
        let len = file.metadata()?.len();
        return Err(reject(&prefix, file, len));
    }
    Ok(())
}
