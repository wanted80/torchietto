//! Read only the image headers needed for intrinsic cover dimensions.
use crate::{
    diagnostic::Diagnostic,
    fsutil::{Result, at},
};
use std::{
    fs::File,
    io::{BufReader, Read, Seek, SeekFrom},
    path::Path,
};
pub(crate) fn cover_size(path: &Path) -> Result<(usize, usize)> {
    let mut f = BufReader::new(at(path, File::open(path))?);
    let mut b = [0u8; 30];
    let len = at(path, f.read(&mut b))?;
    let d = &b[..len];
    let invalid = || Diagnostic::at(path.display(), "invalid cover header or extension");
    let (w, h) = match path.extension().and_then(|s| s.to_str()) {
        Some("png") if d.len() >= 24 && d.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR") => {
            (be32(&d[16..20]), be32(&d[20..24]))
        }
        Some("webp") if d.len() >= 25 && &d[..4] == b"RIFF" && &d[8..12] == b"WEBP" => {
            match &d[12..16] {
                b"VP8X" if d.len() >= 30 => (1 + le24(&d[24..27]), 1 + le24(&d[27..30])),
                b"VP8L" if d[20] == 0x2f => {
                    let bits = u32::from_le_bytes([d[21], d[22], d[23], d[24]]);
                    (1 + (bits & 16383), 1 + ((bits >> 14) & 16383))
                }
                b"VP8 " if d.len() >= 30 && d[23..26] == [0x9d, 1, 0x2a] => (
                    u16::from_le_bytes([d[26], d[27]]) as u32 & 16383,
                    u16::from_le_bytes([d[28], d[29]]) as u32 & 16383,
                ),
                _ => return Err(invalid()),
            }
        }
        Some("jpg") if d.starts_with(&[255, 216]) => {
            at(path, f.seek(SeekFrom::Start(2)))?;
            loop {
                let mut m = [0; 2];
                at(path, f.read_exact(&mut m))?;
                if m[0] != 255 {
                    return Err(invalid());
                }
                while m[1] == 255 {
                    at(path, f.read_exact(&mut m[1..]))?
                }
                if matches!(m[1], 0xda | 0xd9) {
                    return Err(invalid());
                }
                let mut size = [0; 2];
                at(path, f.read_exact(&mut size))?;
                let n = u16::from_be_bytes(size);
                if n < 2 {
                    return Err(invalid());
                }
                if matches!(m[1],0xc0..=0xc3|0xc5..=0xc7|0xc9..=0xcb|0xcd..=0xcf) {
                    let mut v = [0; 5];
                    at(path, f.read_exact(&mut v))?;
                    break (
                        u16::from_be_bytes([v[3], v[4]]) as u32,
                        u16::from_be_bytes([v[1], v[2]]) as u32,
                    );
                }
                at(path, f.seek(SeekFrom::Current(i64::from(n) - 2)))?;
            }
        }
        _ => return Err(invalid()),
    };
    if w == 0 || h == 0 || w > 32768 || h > 32768 {
        return Err(Diagnostic::at(
            path.display(),
            "dimensions must be 1 through 32768 pixels",
        ));
    }
    Ok((w as usize, h as usize))
}
fn be32(s: &[u8]) -> u32 {
    u32::from_be_bytes([s[0], s[1], s[2], s[3]])
}
fn le24(s: &[u8]) -> u32 {
    u32::from_le_bytes([s[0], s[1], s[2], 0])
}
