//! 行の末尾に出す、行ごとの最終変更（GH2）。

use std::ops::Range;
use std::rc::Rc;

use anyhow::Result;
use gpui::{App, Task, Window};
use gpui_kit::component::input::{InlayHintProvider, Rope};
use lsp_types::{InlayHint, InlayHintLabel, Position};
use similar::{DiffTag, TextDiff};

/// 保存した内容の行ごとの表示。未コミットの行は `None`。
pub struct Blame {
    pub saved: String,
    pub lines: Vec<Option<String>>,
}

impl Blame {
    /// 今の内容の行に付ける表示。保存の後に変えた行には付けない。
    pub fn labels(&self, text: &str) -> Vec<(usize, &str)> {
        TextDiff::from_lines(self.saved.as_str(), text)
            .ops()
            .iter()
            .filter(|op| op.tag() == DiffTag::Equal)
            .flat_map(|op| op.old_range().zip(op.new_range()))
            .filter_map(|(old, new)| Some((new, self.lines.get(old)?.as_deref()?)))
            .collect()
    }
}

/// 部品の行内の表示として渡す。`None` は、何も出さない。
pub struct Hints(pub Option<Rc<Blame>>);

impl InlayHintProvider for Hints {
    fn inlay_hints(
        &self,
        text: &Rope,
        _: Range<usize>,
        _: &mut Window,
        _: &mut App,
    ) -> Task<Result<Vec<InlayHint>>> {
        let Some(blame) = &self.0 else {
            return Task::ready(Ok(Vec::new()));
        };
        let text = text.to_string();
        let ends: Vec<u32> = text
            .split('\n')
            .map(|line| line.trim_end_matches('\r').encode_utf16().count() as u32)
            .collect();
        let hints = blame
            .labels(&text)
            .into_iter()
            .filter_map(|(row, label)| {
                Some(InlayHint {
                    position: Position::new(row as u32, *ends.get(row)?),
                    label: InlayHintLabel::String(format!("    {label}")),
                    kind: None,
                    text_edits: None,
                    tooltip: None,
                    padding_left: None,
                    padding_right: None,
                    data: None,
                })
            })
            .collect();
        Task::ready(Ok(hints))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_attribution_on_the_lines_that_were_not_edited() {
        let blame = Blame {
            saved: "a\nb\nc\n".into(),
            lines: vec![Some("one".into()), Some("two".into()), None],
        };
        assert_eq!(blame.labels("a\nb\nc\n"), [(0, "one"), (1, "two")]);
        assert_eq!(blame.labels("new\na\nB\nc\n"), [(1, "one")]);
    }
}
