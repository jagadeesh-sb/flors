//! Python's `os.path.relpath`, lexically, for the file names of a zone budget name file.
use std::io;
use std::path::{Component, Path, PathBuf};

/// `p` made absolute against the current folder, with `.` and `..` resolved by name.
fn absolute(p: &Path) -> PathBuf {
    let full = match p.is_absolute() {
        true => p.to_path_buf(),
        false => std::env::current_dir().unwrap_or_default().join(p),
    };
    let mut out = PathBuf::new();
    for c in full.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

fn same(a: &Component, b: &Component) -> bool {
    let (a, b) = (a.as_os_str(), b.as_os_str());
    // Windows paths compare without case, as ntpath.relpath does.
    match cfg!(windows) {
        true => a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase(),
        false => a == b,
    }
}

/// `path` relative to `start`, with the platform's separator. Paths on different drives
/// are an error, as in Python.
pub fn relpath(path: &Path, start: &Path) -> io::Result<String> {
    let (p, s) = (absolute(path), absolute(start));
    let (pc, sc): (Vec<Component>, Vec<Component>) =
        (p.components().collect(), s.components().collect());
    let common = pc.iter().zip(&sc).take_while(|(a, b)| same(a, b)).count();
    if common == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} is not on the drive of {}", p.display(), s.display()),
        ));
    }
    let mut parts: Vec<String> = vec!["..".to_string(); sc.len() - common];
    parts.extend(
        pc[common..]
            .iter()
            .map(|c| c.as_os_str().to_string_lossy().into_owned()),
    );
    Ok(match parts.is_empty() {
        true => ".".into(),
        false => parts.join(std::path::MAIN_SEPARATOR_STR),
    })
}
