//! Line-based comparison of configuration files, grouped into hunks with context.

use serde::Serialize;
use similar::{ChangeTag, TextDiff as SimilarDiff};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum LineKind {
    Equal,
    Insert,
    Delete,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub kind: LineKind,
    pub old_no: Option<usize>,
    pub new_no: Option<usize>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hunk {
    pub old_start: usize,
    pub new_start: usize,
    pub lines: Vec<Line>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextDiff {
    pub hunks: Vec<Hunk>,
    pub insertions: usize,
    pub deletions: usize,
    pub identical: bool,
}

pub fn diff(old: &str, new: &str) -> TextDiff {
    let d = SimilarDiff::from_lines(old, new);
    let mut hunks = Vec::new();
    let mut ins = 0;
    let mut del = 0;
    for group in d.grouped_ops(3) {
        let mut lines = Vec::new();
        let mut old_start = 0;
        let mut new_start = 0;
        for (i, op) in group.iter().enumerate() {
            if i == 0 {
                old_start = op.old_range().start + 1;
                new_start = op.new_range().start + 1;
            }
            for change in d.iter_changes(op) {
                let kind = match change.tag() {
                    ChangeTag::Equal => LineKind::Equal,
                    ChangeTag::Insert => {
                        ins += 1;
                        LineKind::Insert
                    }
                    ChangeTag::Delete => {
                        del += 1;
                        LineKind::Delete
                    }
                };
                lines.push(Line {
                    kind,
                    old_no: change.old_index().map(|i| i + 1),
                    new_no: change.new_index().map(|i| i + 1),
                    text: change.value().trim_end_matches(['\n', '\r']).to_string(),
                });
            }
        }
        hunks.push(Hunk { old_start, new_start, lines });
    }
    TextDiff { identical: hunks.is_empty(), hunks, insertions: ins, deletions: del }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ini_change() {
        let a = "[Display]\nfShadowDistance=3000\niSize W=1920\n";
        let b = "[Display]\nfShadowDistance=8000\niSize W=1920\nbFull Screen=1\n";
        let d = diff(a, b);
        assert_eq!(d.insertions, 2);
        assert_eq!(d.deletions, 1);
        assert!(!d.identical);
        assert!(diff(a, a).identical);
    }
}
