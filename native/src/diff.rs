//! `git diff` の出力（Unified）を、行の一覧と左右の組にする（GT1、今の版の `diffModel.ts`）。

use std::ops::Range;

/// 表示する行数の上限。
const MAX_LINES: usize = 20_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Context,
    Added,
    Removed,
    Hunk,
    Note,
}

#[derive(Debug)]
pub struct Line {
    pub kind: Kind,
    pub old: Option<u32>,
    pub new: Option<u32>,
    pub text: String,
    /// 対になる行と違う部分（バイト位置）。
    pub changed: Option<Range<usize>>,
}

/// 左右表示の1行。値は `Diff::lines` の位置。
pub type Pair = (Option<usize>, Option<usize>);

#[derive(Debug, Default)]
pub struct Diff {
    pub lines: Vec<Line>,
    pub pairs: Vec<Pair>,
    pub truncated: bool,
}

/// `@@ -a,b +c,d @@` の、開始行と行数。
fn hunk(raw: &str) -> Option<[u32; 4]> {
    let rest = raw.strip_prefix("@@ -")?;
    let (old, rest) = rest.split_once(" +")?;
    let (new, _) = rest.split_once(" @@")?;
    let range = |text: &str| -> Option<(u32, u32)> {
        match text.split_once(',') {
            Some((start, count)) => Some((start.parse().ok()?, count.parse().ok()?)),
            None => Some((text.parse().ok()?, 1)),
        }
    };
    let (old, new) = (range(old)?, range(new)?);
    Some([old.0, old.1, new.0, new.1])
}

/// 共通の先頭と末尾を除いた、違う部分。
fn changed(before: &str, after: &str) -> (Range<usize>, Range<usize>) {
    let prefix: usize = before
        .chars()
        .zip(after.chars())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    let suffix: usize = before[prefix..]
        .chars()
        .rev()
        .zip(after[prefix..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();
    (prefix..before.len() - suffix, prefix..after.len() - suffix)
}

pub fn parse(patch: &str) -> Diff {
    let mut diff = Diff::default();
    let (mut old, mut new, mut old_left, mut new_left) = (0, 0, 0, 0);
    let mut in_hunk = false;
    // 左右の組を待っている、削除と追加の行。
    let (mut removed, mut added) = (Vec::new(), Vec::new());
    for raw in patch.split_terminator('\n') {
        if diff.lines.len() >= MAX_LINES {
            diff.truncated = true;
            break;
        }
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        let index = diff.lines.len();
        let line = |kind, old, new, text: &str| Line {
            kind,
            old,
            new,
            text: text.to_owned(),
            changed: None,
        };
        if raw.starts_with('-') && old_left > 0 {
            // 追加の後の削除は、別のまとまり。
            if !added.is_empty() {
                pair(&mut diff, &mut removed, &mut added);
            }
            diff.lines
                .push(line(Kind::Removed, Some(old), None, &raw[1..]));
            removed.push(index);
            (old, old_left) = (old + 1, old_left - 1);
        } else if raw.starts_with('+') && new_left > 0 {
            diff.lines
                .push(line(Kind::Added, None, Some(new), &raw[1..]));
            added.push(index);
            (new, new_left) = (new + 1, new_left - 1);
        } else if raw.starts_with('\\') {
            continue;
        } else {
            pair(&mut diff, &mut removed, &mut added);
            if let Some([a, b, c, d]) = hunk(raw) {
                (old, old_left, new, new_left, in_hunk) = (a, b, c, d, true);
                diff.lines.push(line(Kind::Hunk, None, None, raw));
            } else if raw.starts_with(' ') && old_left > 0 && new_left > 0 {
                diff.lines
                    .push(line(Kind::Context, Some(old), Some(new), &raw[1..]));
                (old, old_left, new, new_left) = (old + 1, old_left - 1, new + 1, new_left - 1);
            } else {
                // ファイル名の見出しは、パネルに出ているので省く。
                let heading = ["diff --git", "index ", "--- ", "+++ "];
                if heading.iter().any(|prefix| raw.starts_with(prefix)) {
                    in_hunk = false;
                    continue;
                }
                if in_hunk && raw.is_empty() {
                    continue;
                }
                diff.lines.push(line(Kind::Note, None, None, raw));
            }
            diff.pairs.push((Some(index), Some(index)));
        }
    }
    pair(&mut diff, &mut removed, &mut added);
    diff
}

fn pair(diff: &mut Diff, removed: &mut Vec<usize>, added: &mut Vec<usize>) {
    for row in 0..removed.len().max(added.len()) {
        let (left, right) = (removed.get(row).copied(), added.get(row).copied());
        if let (Some(left), Some(right)) = (left, right) {
            let (before, after) = changed(&diff.lines[left].text, &diff.lines[right].text);
            diff.lines[left].changed = Some(before);
            diff.lines[right].changed = Some(after);
        }
        diff.pairs.push((left, right));
    }
    removed.clear();
    added.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATCH: &str = "diff --git a/a b/a\nindex 1..2 100644\n--- a/a\n+++ b/a\n\
        @@ -1,3 +1,4 @@\n same\n-let 値 = 1;\n+let 値 = 20;\n+added\n -- not a header\n";

    #[test]
    fn numbers_lines_pairs_both_sides_and_marks_the_change() {
        let diff = parse(PATCH);
        let lines: Vec<_> = diff
            .lines
            .iter()
            .map(|line| (line.kind, line.old, line.new, line.text.as_str()))
            .collect();
        assert_eq!(
            lines,
            [
                (Kind::Hunk, None, None, "@@ -1,3 +1,4 @@"),
                (Kind::Context, Some(1), Some(1), "same"),
                (Kind::Removed, Some(2), None, "let 値 = 1;"),
                (Kind::Added, None, Some(2), "let 値 = 20;"),
                (Kind::Added, None, Some(3), "added"),
                (Kind::Context, Some(3), Some(4), "-- not a header"),
            ]
        );
        assert_eq!(
            diff.pairs,
            [
                (Some(0), Some(0)),
                (Some(1), Some(1)),
                (Some(2), Some(3)),
                (None, Some(4)),
                (Some(5), Some(5)),
            ]
        );
        let part = |index: usize| {
            let line = &diff.lines[index];
            &line.text[line.changed.clone().unwrap()]
        };
        assert_eq!((part(2), part(3)), ("1", "20"));
    }

    #[test]
    fn keeps_notes_without_hunks() {
        let diff = parse("diff --git a/b b/b\nnew file mode 100644\nBinary files differ\n");
        let notes: Vec<_> = diff.lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(notes, ["new file mode 100644", "Binary files differ"]);
        assert!(parse("").lines.is_empty());
    }
}
