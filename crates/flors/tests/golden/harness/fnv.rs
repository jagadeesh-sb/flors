//! FNV-1a 64 hashes, the same as `scripts/golden_fnv.py`: byte-wise for files and cache
//! keys, word-wise over 64-bit words for decoded values.
use std::path::Path;

/// FNV-1a offset basis.
pub const BASIS: u64 = 0xCBF2_9CE4_8422_2325;
const PRIME: u64 = 0x0000_0100_0000_01B3;
/// The one NaN pattern hashed, so NaN payload bits do not count as a difference.
const QNAN: u64 = 0x7FF8_0000_0000_0000;

/// Continue byte-wise hash `h` over `bytes`.
pub fn bytes(mut h: u64, bytes: &[u8]) -> u64 {
    for b in bytes {
        h = (h ^ u64::from(*b)).wrapping_mul(PRIME);
    }
    h
}

/// Continue word-wise hash `h` over one word.
pub fn word(h: u64, w: u64) -> u64 {
    (h ^ w).wrapping_mul(PRIME)
}

/// The hashed word of a float.
pub fn float_word(x: f64) -> u64 {
    if x.is_nan() {
        QNAN
    } else {
        x.to_bits()
    }
}

/// The hashed word of an integer.
pub fn int_word(i: i64) -> u64 {
    i as u64
}

/// 16 lowercase hex digits, the form stored in the references.
pub fn hex(h: u64) -> String {
    format!("{h:016x}")
}

/// Byte-wise hash of a whole file.
pub fn file(path: &Path) -> std::io::Result<String> {
    Ok(hex(bytes(BASIS, &std::fs::read(path)?)))
}

/// Every file under `root` as sorted forward-slash relative paths.
pub fn tree_files(root: &Path) -> Vec<String> {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<String>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, root, out);
            } else if let Ok(rel) = p.strip_prefix(root) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

/// Cache key of a folder: per file in sorted order its path, a zero byte, its length as 8
/// little-endian bytes, then its bytes. Same as `tree_key` in `golden_fnv.py`.
pub fn tree_key(root: &Path) -> std::io::Result<String> {
    let mut h = BASIS;
    for rel in tree_files(root) {
        let data = std::fs::read(root.join(&rel))?;
        h = bytes(h, rel.as_bytes());
        h = bytes(h, &[0]);
        h = bytes(h, &(data.len() as u64).to_le_bytes());
        h = bytes(h, &data);
    }
    Ok(hex(h))
}
