//! Path safety. Every path that ModCheckpoint writes to is built from a user-selected root
//! folder plus a *validated* relative path, and every existing component on the way is
//! checked so that we never write through a symbolic link or junction.

use std::path::{Component, Path, PathBuf};

use crate::error::{Error, Result};

/// Normalise and validate a relative path stored in a checkpoint ("Data/Textures/x.dds").
/// Rejects absolute paths, drive prefixes, `..`, empty components and NUL bytes.
pub fn validate_rel(rel: &str) -> Result<PathBuf> {
    if rel.is_empty() || rel.contains('\0') {
        return Err(Error::UnsafePath(rel.to_string()));
    }
    let normalised = rel.replace('\\', "/");
    if normalised.starts_with('/') || normalised.contains(':') {
        return Err(Error::UnsafePath(rel.to_string()));
    }
    let mut out = PathBuf::new();
    for part in normalised.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return Err(Error::UnsafePath(rel.to_string()));
        }
        out.push(part);
    }
    for c in out.components() {
        if !matches!(c, Component::Normal(_)) {
            return Err(Error::UnsafePath(rel.to_string()));
        }
    }
    Ok(out)
}

/// Is this filesystem entry a link of any kind (symlink, junction, other reparse point)?
pub fn is_link(meta: &std::fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

/// Join `root` and a validated relative path, refusing if any *existing* component below
/// the root (or the root itself) is a link. Missing components are fine (they will be
/// created as real directories).
pub fn safe_join(root: &Path, rel: &str) -> Result<PathBuf> {
    let rel_path = validate_rel(rel)?;
    let root_meta = std::fs::symlink_metadata(root)
        .map_err(|_| Error::NotFound(format!("folder not found: {}", root.display())))?;
    if is_link(&root_meta) {
        return Err(Error::UnsafePath(format!("{} is a link", root.display())));
    }
    let mut cur = root.to_path_buf();
    for comp in rel_path.components() {
        cur.push(comp);
        match std::fs::symlink_metadata(&cur) {
            Ok(m) if is_link(&m) => {
                return Err(Error::UnsafePath(format!("{} is a link", cur.display())));
            }
            Ok(_) => {}
            Err(_) => break, // does not exist yet; nothing below can be a link either
        }
    }
    Ok(root.join(rel_path))
}

/// Relative path from a root to a file found by walking it, always with '/' separators.
pub fn to_rel_string(root: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    let mut parts = Vec::new();
    for c in rel.components() {
        match c {
            Component::Normal(s) => parts.push(s.to_str()?.to_string()),
            _ => return None,
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_traversal_and_absolute() {
        for bad in ["", "../x", "a/../../b", "/etc/passwd", "C:/Windows/x", "C:\\x", "a//b", "a/./b", "a\0b", "\\\\server\\share"] {
            assert!(validate_rel(bad).is_err(), "{bad:?} should be rejected");
        }
        assert!(validate_rel("Data/Textures/a b.dds").is_ok());
        assert!(validate_rel("Mods\\SkyUI\\x.esp").is_ok());
        assert!(validate_rel("Ünïcödé/файл.ini").is_ok());
    }
}
