//! HEAD との違い（行番号の横の印と戻す操作）と、マージの競合の記号（GT1）。画面に依存しない。

use std::ops::Range;

use similar::{DiffTag, TextDiff};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    Added,
    Modified,
    Deleted,
}

/// 変更のまとまり。行は0始まり。
#[derive(Clone, Debug, PartialEq)]
pub struct Hunk {
    pub change: Change,
    /// 今の内容の行。削除だけなら空で、始まりは消えた位置。
    pub lines: Range<usize>,
    /// 元の内容の行。
    pub base: Range<usize>,
}

impl Hunk {
    /// `row` に印を出すか。
    pub fn covers(&self, row: usize) -> bool {
        self.lines.contains(&row) || (self.lines.is_empty() && self.lines.start == row)
    }
}

pub fn hunks(base: &str, text: &str) -> Vec<Hunk> {
    TextDiff::from_lines(base, text)
        .ops()
        .iter()
        .filter_map(|op| {
            let change = match op.tag() {
                DiffTag::Equal => return None,
                DiffTag::Insert => Change::Added,
                DiffTag::Delete => Change::Deleted,
                DiffTag::Replace => Change::Modified,
            };
            Some(Hunk {
                change,
                lines: op.new_range(),
                base: op.old_range(),
            })
        })
        .collect()
}

/// `hunk` の行を、元の内容に戻す。
pub fn revert(base: &str, text: &str, hunk: &Hunk) -> String {
    let old: Vec<_> = base.split_inclusive('\n').collect();
    let mut lines: Vec<_> = text.split_inclusive('\n').collect();
    lines.splice(hunk.lines.clone(), old[hunk.base.clone()].iter().copied());
    lines.concat()
}

/// 競合の1か所。行は0始まりで、記号の行を指す。
#[derive(Clone, Debug, PartialEq)]
pub struct Conflict {
    pub start: usize,
    /// 共通の祖先（`|||||||`）。
    pub base: Option<usize>,
    pub middle: usize,
    pub end: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Choice {
    Current,
    Incoming,
    Both,
}

fn marker(line: &str, mark: &str) -> bool {
    let line = line.trim_end_matches(['\r', '\n']);
    line.strip_prefix(mark)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
}

pub fn conflicts(text: &str) -> Vec<Conflict> {
    let mut found = Vec::new();
    let (mut start, mut base, mut middle) = (None, None, None);
    for (index, line) in text.split_inclusive('\n').enumerate() {
        if marker(line, "<<<<<<<") {
            (start, base, middle) = (Some(index), None, None);
        } else if marker(line, "|||||||") && middle.is_none() {
            base = start.map(|_| index);
        } else if marker(line, "=======") && start.is_some() {
            middle = Some(index);
        } else if marker(line, ">>>>>>>") {
            if let (Some(start), Some(middle)) = (start, middle) {
                found.push(Conflict {
                    start,
                    base,
                    middle,
                    end: index,
                });
            }
            (start, base, middle) = (None, None, None);
        }
    }
    found
}

/// 記号の行を含めて、選んだ側の内容に置き換える。
pub fn resolve(text: &str, conflict: &Conflict, choice: Choice) -> String {
    let mut lines: Vec<_> = text.split_inclusive('\n').collect();
    let current = conflict.start + 1..conflict.base.unwrap_or(conflict.middle);
    let incoming = conflict.middle + 1..conflict.end;
    let kept: Vec<_> = match choice {
        Choice::Current => lines[current].to_vec(),
        Choice::Incoming => lines[incoming].to_vec(),
        Choice::Both => [&lines[current], &lines[incoming]].concat(),
    };
    lines.splice(conflict.start..=conflict.end, kept);
    lines.concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_changed_lines_and_reverts_one_of_them() {
        let base = "a\nb\nc\nd\n";
        let text = "a\nB\nc\nd\ne\n";
        let found = hunks(base, text);
        assert_eq!(
            found
                .iter()
                .map(|h| (h.change, h.lines.clone()))
                .collect::<Vec<_>>(),
            [(Change::Modified, 1..2), (Change::Added, 4..5)]
        );
        assert_eq!(revert(base, text, &found[0]), "a\nb\nc\nd\ne\n");
        let removed = hunks(base, "a\nc\nd\n");
        assert_eq!(removed[0].change, Change::Deleted);
        assert!(removed[0].covers(1));
        assert_eq!(revert(base, "a\nc\nd\n", &removed[0]), base);
    }

    #[test]
    fn resolves_a_conflict_with_either_or_both_sides() {
        let text = "x\r\n<<<<<<< ours\r\n1\r\n||||||| base\r\n0\r\n=======\r\n2\r\n>>>>>>> theirs\r\ny\r\n";
        let found = conflicts(text);
        assert_eq!(found.len(), 1);
        let choose = |choice| resolve(text, &found[0], choice);
        assert_eq!(choose(Choice::Current), "x\r\n1\r\ny\r\n");
        assert_eq!(choose(Choice::Incoming), "x\r\n2\r\ny\r\n");
        assert_eq!(choose(Choice::Both), "x\r\n1\r\n2\r\ny\r\n");
        assert!(conflicts("Title\n=======\n").is_empty());
    }

    #[test]
    fn keeps_a_blank_side_and_leaves_incomplete_markers() {
        let blank = "<<<<<<< a\n\n=======\n>>>>>>> b\n";
        let found = conflicts(blank);
        assert_eq!(resolve(blank, &found[0], Choice::Current), "\n");
        assert_eq!(resolve(blank, &found[0], Choice::Incoming), "");
        for incomplete in [
            "<<<<<<< a\n1\n",
            "<<<<<<< a\n1\n>>>>>>> b\n",
            "=======\n2\n>>>>>>> b\n",
            "<<<<<<<a\n=======\n>>>>>>> b\n",
        ] {
            assert!(conflicts(incomplete).is_empty(), "{incomplete:?}");
        }
    }
}
