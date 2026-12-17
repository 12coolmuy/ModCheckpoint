//! Read-only check for running game processes (by executable name). ModCheckpoint never
//! attaches to, injects into or otherwise touches other processes.

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};

pub fn running_matches(names: &[String]) -> Vec<String> {
    let wanted: Vec<String> = names.iter().map(|n| n.trim().to_lowercase()).filter(|n| !n.is_empty()).collect();
    if wanted.is_empty() {
        return vec![];
    }
    let mut sys = System::new_with_specifics(RefreshKind::nothing().with_processes(ProcessRefreshKind::nothing()));
    sys.refresh_processes(ProcessesToUpdate::All, true);
    let mut found: Vec<String> = sys
        .processes()
        .values()
        .filter_map(|p| {
            let n = p.name().to_string_lossy().to_lowercase();
            let n_noext = n.strip_suffix(".exe").unwrap_or(&n).to_string();
            wanted
                .iter()
                .find(|w| **w == n || w.strip_suffix(".exe").map(|x| x == n_noext).unwrap_or(**w == n_noext))
                .map(|_| p.name().to_string_lossy().to_string())
        })
        .collect();
    found.sort();
    found.dedup();
    found
}
