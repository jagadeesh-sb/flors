//! Little-endian reads over a whole output file held in memory.
//!
//! MODFLOW 6 opens its binary output as Fortran stream files, so there are no record
//! markers: every reader walks the bytes with this cursor and turns a short read into
//! an `InvalidData` error instead of a panic.
use std::io;

/// An `InvalidData` error with a message naming what was wrong.
pub(crate) fn bad(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

/// A `NotFound` error for a requested time, record or name that is not in the file.
pub(crate) fn missing(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::NotFound, msg.into())
}

/// Read a file, refusing an empty one as FloPy does.
pub(crate) fn read_file(path: &std::path::Path) -> io::Result<Vec<u8>> {
    let b = std::fs::read(path)?;
    if b.is_empty() {
        return Err(bad(format!("file is empty: {}", path.display())));
    }
    Ok(b)
}

/// Position in a byte slice.
pub(crate) struct Cursor<'a> {
    pub b: &'a [u8],
    pub pos: usize,
}

impl<'a> Cursor<'a> {
    pub fn new(b: &'a [u8]) -> Self {
        Cursor { b, pos: 0 }
    }

    pub fn at_end(&self) -> bool {
        self.pos >= self.b.len()
    }

    pub fn take(&mut self, n: usize) -> io::Result<&'a [u8]> {
        let end = self.pos.checked_add(n).filter(|&e| e <= self.b.len());
        let end = end.ok_or_else(|| {
            bad(format!(
                "truncated file: needed {n} bytes at offset {}, file has {}",
                self.pos,
                self.b.len()
            ))
        })?;
        let s = &self.b[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    pub fn skip(&mut self, n: usize) -> io::Result<()> {
        self.take(n).map(|_| ())
    }

    pub fn i32(&mut self) -> io::Result<i32> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    pub fn f64(&mut self) -> io::Result<f64> {
        Ok(f64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }

    pub fn f32(&mut self) -> io::Result<f32> {
        Ok(f32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    /// `n` characters exactly as stored (Fortran pads with blanks).
    pub fn raw_text(&mut self, n: usize) -> io::Result<String> {
        Ok(String::from_utf8_lossy(self.take(n)?).into_owned())
    }

    /// `n` characters with surrounding blanks removed, as FloPy's `read_text` returns them.
    pub fn text(&mut self, n: usize) -> io::Result<String> {
        Ok(self.raw_text(n)?.trim().to_string())
    }
}

/// Decode `n` doubles starting at byte `at`; the caller has checked the bounds.
pub(crate) fn f64s(b: &[u8], at: usize, n: usize) -> Vec<f64> {
    let (chunks, _) = b[at..at + 8 * n].as_chunks::<8>();
    chunks.iter().map(|c| f64::from_le_bytes(*c)).collect()
}
