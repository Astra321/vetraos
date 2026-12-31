//! Line-by-line comparison of two texts, for the change preview in AI Studio.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffLine {
    Same(String),
    Removed(String),
    Added(String),
    /// Unchanged lines that are left out
    Skipped(usize),
}

/// Above this many cells the comparison would take too much memory.
const MAX_CELLS: usize = 6_000_000;

pub fn diff_lines(old: &str, new: &str, context: usize) -> Vec<DiffLine> {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let tail = a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (ma, mb) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);

    let mut all: Vec<DiffLine> = a[..head].iter().map(|l| DiffLine::Same(l.to_string())).collect();
    if ma.len().saturating_mul(mb.len()) > MAX_CELLS {
        all.extend(ma.iter().map(|l| DiffLine::Removed(l.to_string())));
        all.extend(mb.iter().map(|l| DiffLine::Added(l.to_string())));
    } else {
        // Length of the longest common part of the rest, for every pair of positions
        let w = mb.len() + 1;
        let mut lcs = vec![0u32; (ma.len() + 1) * w];
        for i in (0..ma.len()).rev() {
            for j in (0..mb.len()).rev() {
                lcs[i * w + j] = if ma[i] == mb[j] {
                    lcs[(i + 1) * w + j + 1] + 1
                } else {
                    lcs[(i + 1) * w + j].max(lcs[i * w + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < ma.len() || j < mb.len() {
            if i < ma.len() && j < mb.len() && ma[i] == mb[j] {
                all.push(DiffLine::Same(ma[i].to_string()));
                i += 1;
                j += 1;
            } else if j == mb.len() || (i < ma.len() && lcs[(i + 1) * w + j] >= lcs[i * w + j + 1]) {
                all.push(DiffLine::Removed(ma[i].to_string()));
                i += 1;
            } else {
                all.push(DiffLine::Added(mb[j].to_string()));
                j += 1;
            }
        }
    }
    all.extend(a[a.len() - tail..].iter().map(|l| DiffLine::Same(l.to_string())));
    shorten(all, context)
}

/// Keeps `context` unchanged lines around each change.
fn shorten(all: Vec<DiffLine>, context: usize) -> Vec<DiffLine> {
    let changed: Vec<usize> = all
        .iter()
        .enumerate()
        .filter(|(_, l)| !matches!(l, DiffLine::Same(_)))
        .map(|(i, _)| i)
        .collect();
    let mut keep = vec![false; all.len()];
    for i in changed {
        let last = (i + context).min(all.len() - 1);
        keep[i.saturating_sub(context)..=last].iter_mut().for_each(|k| *k = true);
    }
    let mut out = Vec::new();
    let mut skipped = 0;
    for (line, keep) in all.into_iter().zip(keep) {
        if keep {
            if skipped > 0 {
                out.push(DiffLine::Skipped(std::mem::take(&mut skipped)));
            }
            out.push(line);
        } else {
            skipped += 1;
        }
    }
    if skipped > 0 {
        out.push(DiffLine::Skipped(skipped));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use DiffLine::*;

    #[test]
    fn shows_changes_with_context() {
        let old = "a\nb\nc\nd\ne\nf";
        let new = "a\nb\nc\nX\ne\nf\ng";
        assert_eq!(
            diff_lines(old, new, 1),
            [
                Skipped(2),
                Same("c".into()),
                Removed("d".into()),
                Added("X".into()),
                Same("e".into()),
                Same("f".into()),
                Added("g".into())
            ]
        );
    }

    #[test]
    fn new_empty_and_equal_texts() {
        assert_eq!(diff_lines("", "a\nb", 3), [Added("a".into()), Added("b".into())]);
        assert_eq!(diff_lines("a", "", 3), [Removed("a".into())]);
        assert_eq!(diff_lines("a\nb", "a\nb", 3), [Skipped(2)]);
        assert!(diff_lines("", "", 3).is_empty());
    }

    #[test]
    fn a_huge_rewrite_still_lists_every_line() {
        let old: String = (0..3000).map(|i| format!("o{i}\n")).collect();
        let new: String = (0..3000).map(|i| format!("n{i}\n")).collect();
        assert_eq!(diff_lines(&old, &new, 2).len(), 6000);
    }
}
