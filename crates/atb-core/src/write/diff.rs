//! Line diffs and hunk trimming for dry-run previews.

use super::{DiffKind, DiffLine};

pub(super) fn trim_context(lines: Vec<DiffLine>, context: usize) -> Vec<DiffLine> {
    if !lines.iter().any(|line| line.kind != DiffKind::Context) {
        return Vec::new();
    }
    let mut keep = vec![false; lines.len()];
    for (index, line) in lines.iter().enumerate() {
        if line.kind == DiffKind::Context {
            continue;
        }
        let low = index.saturating_sub(context);
        let high = (index + context).min(lines.len() - 1);
        for slot in &mut keep[low..=high] {
            *slot = true;
        }
    }
    let mut out = Vec::with_capacity(lines.len());
    let mut skipped = false;
    for (index, line) in lines.into_iter().enumerate() {
        if keep[index] {
            out.push(line);
            skipped = false;
        } else if !skipped {
            out.push(DiffLine {
                kind: DiffKind::Skip,
                text: "⋯".into(),
                old_line: None,
                new_line: None,
            });
            skipped = true;
        }
    }
    out
}

/// Line diff via longest-common-subsequence. Files here are configuration-sized.
pub fn diff_lines(before: &str, after: &str) -> Vec<DiffLine> {
    let a: Vec<&str> = before.lines().collect();
    let b: Vec<&str> = after.lines().collect();

    if a.len() * b.len() > 4_000_000 {
        // Pathological size: fall back to a whole-file replacement view.
        let mut out = Vec::new();
        for (i, line) in a.iter().enumerate() {
            out.push(DiffLine {
                kind: DiffKind::Remove,
                text: (*line).into(),
                old_line: Some(i + 1),
                new_line: None,
            });
        }
        for (i, line) in b.iter().enumerate() {
            out.push(DiffLine {
                kind: DiffKind::Add,
                text: (*line).into(),
                old_line: None,
                new_line: Some(i + 1),
            });
        }
        return out;
    }

    let mut dp = vec![vec![0u32; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            dp[i][j] = if a[i] == b[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }

    let mut out = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            out.push(DiffLine {
                kind: DiffKind::Context,
                text: a[i].into(),
                old_line: Some(i + 1),
                new_line: Some(j + 1),
            });
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            out.push(DiffLine {
                kind: DiffKind::Remove,
                text: a[i].into(),
                old_line: Some(i + 1),
                new_line: None,
            });
            i += 1;
        } else {
            out.push(DiffLine {
                kind: DiffKind::Add,
                text: b[j].into(),
                old_line: None,
                new_line: Some(j + 1),
            });
            j += 1;
        }
    }
    while i < a.len() {
        out.push(DiffLine {
            kind: DiffKind::Remove,
            text: a[i].into(),
            old_line: Some(i + 1),
            new_line: None,
        });
        i += 1;
    }
    while j < b.len() {
        out.push(DiffLine {
            kind: DiffKind::Add,
            text: b[j].into(),
            old_line: None,
            new_line: Some(j + 1),
        });
        j += 1;
    }
    out
}
