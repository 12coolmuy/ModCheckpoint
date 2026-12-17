//! Content-addressed object store. Each unique file content is stored once, named by its
//! BLAKE3 hash: `objects/ab/cdef0123…`. Identical files across folders, checkpoints and games
//! share a single copy.
//!
//! Writes are crash-safe: content is streamed into a temporary file while being hashed,
//! flushed to disk, and only then renamed into place. An object file therefore either does
//! not exist or contains exactly the bytes its name promises.

use std::fs::{self, File};
use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::{Error, IoContext, Result};

const BUF: usize = 256 * 1024;
static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub struct ObjectStore {
    root: PathBuf,
}

impl ObjectStore {
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let root = root.into();
        fs::create_dir_all(root.join("tmp")).at(&root)?;
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn path_of(&self, hash: &str) -> PathBuf {
        self.root.join(&hash[..2]).join(&hash[2..])
    }

    pub fn has(&self, hash: &str) -> bool {
        is_valid_hash(hash) && self.path_of(hash).is_file()
    }

    fn tmp_path(&self) -> PathBuf {
        let n = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        self.root.join("tmp").join(format!("{}-{}.part", std::process::id(), n))
    }

    /// Copy a file into the store, hashing while copying (one read of the source).
    /// Returns (hash, size). If identical content already exists, the copy is discarded.
    pub fn put_file(&self, src: &Path, on_bytes: &mut dyn FnMut(u64)) -> Result<(String, u64)> {
        let file = File::open(src).map_err(|e| map_open_err(src, e))?;
        self.put_reader(file, src, on_bytes)
    }

    pub fn put_reader(&self, reader: impl Read, label: &Path, on_bytes: &mut dyn FnMut(u64)) -> Result<(String, u64)> {
        let tmp = self.tmp_path();
        let result = (|| {
            let mut out = File::create(&tmp).at(&tmp)?;
            let mut hasher = blake3::Hasher::new();
            let mut reader = BufReader::with_capacity(BUF, reader);
            let mut buf = vec![0u8; BUF];
            let mut total = 0u64;
            loop {
                let n = reader.read(&mut buf).map_err(|e| map_open_err(label, e))?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
                out.write_all(&buf[..n]).at(&tmp)?;
                total += n as u64;
                on_bytes(n as u64);
            }
            out.sync_all().at(&tmp)?;
            drop(out);
            let hash = hasher.finalize().to_hex().to_string();
            let dest = self.path_of(&hash);
            if dest.is_file() {
                fs::remove_file(&tmp).at(&tmp)?;
            } else {
                fs::create_dir_all(dest.parent().unwrap()).at(&dest)?;
                fs::rename(&tmp, &dest).at(&dest)?;
                set_readonly(&dest);
            }
            Ok((hash, total))
        })();
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result
    }

    /// Re-hash a stored object and confirm it matches its name.
    pub fn verify(&self, hash: &str) -> Result<()> {
        if !is_valid_hash(hash) {
            return Err(Error::Integrity(format!("invalid object id {hash}")));
        }
        let p = self.path_of(hash);
        let actual = hash_file(&p).map_err(|_| Error::Integrity(format!("object {} is missing", short(hash))))?;
        if actual != hash {
            return Err(Error::Integrity(format!("object {} is corrupted (content changed on disk)", short(hash))));
        }
        Ok(())
    }

    pub fn open_object(&self, hash: &str) -> Result<File> {
        let p = self.path_of(hash);
        File::open(&p).map_err(|_| Error::Integrity(format!("object {} is missing", short(hash))))
    }

    pub fn remove(&self, hash: &str) -> Result<()> {
        let p = self.path_of(hash);
        if p.exists() {
            clear_readonly(&p);
            fs::remove_file(&p).at(&p)?;
        }
        Ok(())
    }

    /// All object hashes currently on disk.
    pub fn list(&self) -> Result<Vec<String>> {
        let mut out = Vec::new();
        for d in fs::read_dir(&self.root).at(&self.root)? {
            let d = d.at(&self.root)?;
            let name = d.file_name().to_string_lossy().to_string();
            if name.len() != 2 || !d.path().is_dir() {
                continue;
            }
            for f in fs::read_dir(d.path()).at(d.path())? {
                let f = f.at(d.path())?;
                let h = format!("{}{}", name, f.file_name().to_string_lossy());
                if is_valid_hash(&h) {
                    out.push(h);
                }
            }
        }
        Ok(out)
    }

    /// Remove leftover temporary files from interrupted writes.
    pub fn clean_tmp(&self) {
        if let Ok(rd) = fs::read_dir(self.root.join("tmp")) {
            for e in rd.flatten() {
                let _ = fs::remove_file(e.path());
            }
        }
    }
}

pub fn hash_file(path: &Path) -> std::io::Result<String> {
    let mut f = BufReader::with_capacity(BUF, File::open(path)?);
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; BUF];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

pub fn is_valid_hash(h: &str) -> bool {
    h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

pub fn short(h: &str) -> &str {
    &h[..h.len().min(10)]
}

fn map_open_err(path: &Path, e: std::io::Error) -> Error {
    // ERROR_SHARING_VIOLATION (32) / ERROR_LOCK_VIOLATION (33) on Windows.
    if matches!(e.raw_os_error(), Some(32) | Some(33)) {
        Error::Locked(path.display().to_string())
    } else {
        Error::Io { path: path.to_path_buf(), source: e }
    }
}

pub fn set_readonly(p: &Path) {
    if let Ok(m) = fs::metadata(p) {
        let mut perm = m.permissions();
        perm.set_readonly(true);
        let _ = fs::set_permissions(p, perm);
    }
}

#[allow(clippy::permissions_set_readonly_false)]
pub fn clear_readonly(p: &Path) {
    if let Ok(m) = fs::metadata(p) {
        let mut perm = m.permissions();
        if perm.readonly() {
            perm.set_readonly(false);
            let _ = fs::set_permissions(p, perm);
        }
    }
}
