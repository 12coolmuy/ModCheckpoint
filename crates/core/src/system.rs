use std::path::Path;

use sysinfo::Disks;

/// Free bytes on the disk that holds `path` (None if it cannot be determined).
pub fn available_space(path: &Path) -> Option<u64> {
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let t = target.to_string_lossy().trim_start_matches(r"\\?\").to_lowercase();
    let disks = Disks::new_with_refreshed_list();
    disks
        .list()
        .iter()
        .filter(|d| {
            let m = d.mount_point().to_string_lossy().to_lowercase();
            !m.is_empty() && t.starts_with(&m)
        })
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| d.available_space())
}
