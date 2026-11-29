//! Line diff (Myers' O(ND) algorithm), side-by-side rows and hunks for the
//! Diff window, and per-hunk revert.

/// One step of an edit script turning `old` into `new`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Equal { old: usize, new: usize },
    Delete { old: usize },
    Insert { new: usize },
}

/// Shortest edit script between two line lists.
pub fn diff_lines<S: AsRef<str>>(old: &[S], new: &[S]) -> Vec<Op> {
    let (n, m) = (old.len(), new.len());
    // Trim the common prefix and suffix: most diffs are small.
    let mut pre = 0;
    while pre < n && pre < m && old[pre].as_ref() == new[pre].as_ref() {
        pre += 1;
    }
    let mut suf = 0;
    while suf < n - pre && suf < m - pre && old[n - 1 - suf].as_ref() == new[m - 1 - suf].as_ref() {
        suf += 1;
    }
    let a: Vec<&str> = old[pre..n - suf].iter().map(|s| s.as_ref()).collect();
    let b: Vec<&str> = new[pre..m - suf].iter().map(|s| s.as_ref()).collect();
    let mut ops: Vec<Op> = (0..pre).map(|i| Op::Equal { old: i, new: i }).collect();
    for op in myers(&a, &b) {
        ops.push(match op {
            Op::Equal { old, new } => Op::Equal {
                old: old + pre,
                new: new + pre,
            },
            Op::Delete { old } => Op::Delete { old: old + pre },
            Op::Insert { new } => Op::Insert { new: new + pre },
        });
    }
    ops.extend((0..suf).map(|i| Op::Equal {
        old: n - suf + i,
        new: m - suf + i,
    }));
    ops
}

fn myers(a: &[&str], b: &[&str]) -> Vec<Op> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let max = (n + m) as usize;
    if max == 0 {
        return Vec::new();
    }
    let off = max as isize;
    let mut v = vec![0isize; 2 * max + 2];
    let mut trace: Vec<Vec<isize>> = Vec::new();
    'outer: for d in 0..=max as isize {
        trace.push(v.clone());
        let mut k = -d;
        while k <= d {
            let i = (k + off) as usize;
            let mut x = if k == -d || (k != d && v[i - 1] < v[i + 1]) {
                v[i + 1]
            } else {
                v[i - 1] + 1
            };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[i] = x;
            if x >= n && y >= m {
                trace.push(v.clone());
                break 'outer;
            }
            k += 2;
        }
    }
    // Walk the trace backwards from (n, m).
    let mut ops = Vec::new();
    let (mut x, mut y) = (n, m);
    for d in (1..trace.len() as isize - 1).rev() {
        let v = &trace[d as usize];
        let k = x - y;
        let i = (k + off) as usize;
        let prev_k = if k == -d || (k != d && v[i - 1] < v[i + 1]) {
            k + 1
        } else {
            k - 1
        };
        let prev_x = v[(prev_k + off) as usize];
        let prev_y = prev_x - prev_k;
        while x > prev_x && y > prev_y {
            x -= 1;
            y -= 1;
            ops.push(Op::Equal {
                old: x as usize,
                new: y as usize,
            });
        }
        if x == prev_x {
            y -= 1;
            ops.push(Op::Insert { new: y as usize });
        } else {
            x -= 1;
            ops.push(Op::Delete { old: x as usize });
        }
    }
    while x > 0 && y > 0 {
        x -= 1;
        y -= 1;
        ops.push(Op::Equal {
            old: x as usize,
            new: y as usize,
        });
    }
    ops.reverse();
    ops
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    Same,
    /// Old line replaced by the new line on the same row.
    Changed,
    Deleted,
    Inserted,
}

/// One row of the side-by-side view: 0-based line numbers on each side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub old: Option<usize>,
    pub new: Option<usize>,
    pub kind: RowKind,
}

/// A run of changed rows, with the line ranges it covers on each side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunk {
    /// Index range into the rows.
    pub rows: std::ops::Range<usize>,
    pub old: std::ops::Range<usize>,
    pub new: std::ops::Range<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SideBySide {
    pub rows: Vec<Row>,
    pub hunks: Vec<Hunk>,
    pub added: usize,
    pub removed: usize,
}

/// Pair deletions with insertions of each change block so a modified line
/// sits next to its replacement.
pub fn side_by_side<S: AsRef<str>>(old: &[S], new: &[S]) -> SideBySide {
    let ops = diff_lines(old, new);
    let mut out = SideBySide::default();
    let mut i = 0;
    while i < ops.len() {
        if let Op::Equal { old, new } = ops[i] {
            out.rows.push(Row {
                old: Some(old),
                new: Some(new),
                kind: RowKind::Same,
            });
            i += 1;
            continue;
        }
        let start = i;
        while i < ops.len() && !matches!(ops[i], Op::Equal { .. }) {
            i += 1;
        }
        let dels: Vec<usize> = ops[start..i]
            .iter()
            .filter_map(|o| match o {
                Op::Delete { old } => Some(*old),
                _ => None,
            })
            .collect();
        let ins: Vec<usize> = ops[start..i]
            .iter()
            .filter_map(|o| match o {
                Op::Insert { new } => Some(*new),
                _ => None,
            })
            .collect();
        out.removed += dels.len();
        out.added += ins.len();
        // Where the block sits on each side, even when one side is empty.
        let old_at = dels
            .first()
            .copied()
            .unwrap_or_else(|| next_old(&ops, i, old.len()));
        let new_at = ins
            .first()
            .copied()
            .unwrap_or_else(|| next_new(&ops, i, new.len()));
        let row_start = out.rows.len();
        for j in 0..dels.len().max(ins.len()) {
            let (o, n) = (dels.get(j).copied(), ins.get(j).copied());
            out.rows.push(Row {
                old: o,
                new: n,
                kind: match (o, n) {
                    (Some(_), Some(_)) => RowKind::Changed,
                    (Some(_), None) => RowKind::Deleted,
                    _ => RowKind::Inserted,
                },
            });
        }
        out.hunks.push(Hunk {
            rows: row_start..out.rows.len(),
            old: old_at..old_at + dels.len(),
            new: new_at..new_at + ins.len(),
        });
    }
    out
}

fn next_old(ops: &[Op], from: usize, len: usize) -> usize {
    ops[from..]
        .iter()
        .find_map(|o| match o {
            Op::Equal { old, .. } | Op::Delete { old } => Some(*old),
            Op::Insert { .. } => None,
        })
        .unwrap_or(len)
}

fn next_new(ops: &[Op], from: usize, len: usize) -> usize {
    ops[from..]
        .iter()
        .find_map(|o| match o {
            Op::Equal { new, .. } | Op::Insert { new } => Some(*new),
            Op::Delete { .. } => None,
        })
        .unwrap_or(len)
}

/// Split text into lines, keeping line breaks so joining restores it.
pub fn split_keep(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

/// `new` with hunk `h` put back to its `old` lines (both split with
/// [`split_keep`]).
pub fn revert_hunk(old: &[&str], new: &[&str], h: &Hunk) -> String {
    let mut out = String::new();
    for l in &new[..h.new.start] {
        out.push_str(l);
    }
    for l in &old[h.old.clone()] {
        out.push_str(l);
    }
    for l in &new[h.new.end..] {
        out.push_str(l);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(old: &[&str], new: &[&str], ops: &[Op]) -> Vec<String> {
        // Rebuild `new` from the script to check it is a valid edit.
        let mut out = Vec::new();
        for op in ops {
            match *op {
                Op::Equal { old: o, new: n } => {
                    assert_eq!(old[o], new[n]);
                    out.push(old[o].to_owned());
                }
                Op::Insert { new: n } => out.push(new[n].to_owned()),
                Op::Delete { .. } => {}
            }
        }
        out
    }

    #[test]
    fn scripts_are_minimal_and_valid() {
        let cases: &[(&[&str], &[&str], usize)] = &[
            (&["a", "b", "c"], &["a", "b", "c"], 0),
            (&[], &["x"], 1),
            (&["x"], &[], 1),
            (
                &["a", "b", "c", "a", "b", "b", "a"],
                &["c", "b", "a", "b", "a", "c"],
                5,
            ),
            (
                &["fun carve", "return r", "}"],
                &["fun carve", "val rng", "return s", "}"],
                3,
            ),
        ];
        for (old, new, edits) in cases {
            let ops = diff_lines(old, new);
            assert_eq!(apply(old, new, &ops), *new);
            let n = ops
                .iter()
                .filter(|o| !matches!(o, Op::Equal { .. }))
                .count();
            assert_eq!(n, *edits, "{old:?} → {new:?}: {ops:?}");
        }
    }

    #[test]
    fn side_by_side_pairs_changes_like_the_artboard() {
        let old = ["fun carve() {", "  return carveRecursive()", "}", ""];
        let new = [
            "fun carve() {",
            "  val rng = Random()",
            "  return carveWithStack(rng)",
            "}",
            "",
        ];
        let sbs = side_by_side(&old, &new);
        assert_eq!((sbs.added, sbs.removed), (2, 1));
        assert_eq!(sbs.hunks.len(), 1);
        let kinds: Vec<RowKind> = sbs.rows.iter().map(|r| r.kind).collect();
        assert_eq!(
            kinds,
            [
                RowKind::Same,
                RowKind::Changed,
                RowKind::Inserted,
                RowKind::Same,
                RowKind::Same
            ]
        );
        assert_eq!(sbs.hunks[0].old, 1..2);
        assert_eq!(sbs.hunks[0].new, 1..3);
        // Pure insertion still knows where it sits on the old side.
        let sbs = side_by_side(&["a", "c"], &["a", "b", "c"]);
        assert_eq!(sbs.hunks[0].old, 1..1);
        assert_eq!(sbs.hunks[0].new, 1..2);
    }

    #[test]
    fn revert_one_hunk_keeps_the_others() {
        let old = "a\nb\nc\nd\ne\n";
        let new = "a\nB\nc\nd\nE\nf\n";
        let (o, n) = (split_keep(old), split_keep(new));
        let sbs = side_by_side(&o, &n);
        assert_eq!(sbs.hunks.len(), 2);
        assert_eq!(revert_hunk(&o, &n, &sbs.hunks[0]), "a\nb\nc\nd\nE\nf\n");
        assert_eq!(revert_hunk(&o, &n, &sbs.hunks[1]), "a\nB\nc\nd\ne\n");
    }

    #[test]
    fn large_inputs_stay_fast() {
        let old: Vec<String> = (0..5000).map(|i| format!("line {i}")).collect();
        let mut new = old.clone();
        new[2500] = "changed".into();
        new.insert(100, "inserted".into());
        let t = std::time::Instant::now();
        let sbs = side_by_side(&old, &new);
        assert_eq!((sbs.added, sbs.removed), (2, 1));
        assert!(t.elapsed().as_millis() < 500);
    }
}
