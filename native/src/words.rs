//! ファイル内の単語の補完（SE3）。型に基づく補完は、言語サーバーで足す。

use std::collections::BTreeSet;

use anyhow::Result;
use gpui::{App, Task, Window};
use gpui_kit::component::{input::CompletionProvider, Rope, RopeExt as _};
use lsp_types::{
    CompletionContext, CompletionItem, CompletionItemKind, CompletionResponse, CompletionTextEdit,
    Range, TextEdit,
};

/// 出す候補の上限。
const SHOWN: usize = 50;

fn word(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

/// `offset` で打っている単語の始まりと、それで始まるほかの単語。
pub fn candidates(text: &str, offset: usize) -> (usize, Vec<String>) {
    let start = text[..offset]
        .char_indices()
        .rev()
        .take_while(|(_, character)| word(*character))
        .last()
        .map_or(offset, |(at, _)| at);
    let typed = &text[start..offset];
    if typed.is_empty() {
        return (start, Vec::new());
    }
    let found: BTreeSet<&str> = text
        .split(|character| !word(character))
        .filter(|found| found.len() > typed.len() && found.starts_with(typed))
        .collect();
    (
        start,
        found.into_iter().take(SHOWN).map(str::to_owned).collect(),
    )
}

pub struct Words;

impl CompletionProvider for Words {
    fn completions(
        &self,
        text: &Rope,
        offset: usize,
        _: CompletionContext,
        _: &mut Window,
        _: &mut App,
    ) -> Task<Result<CompletionResponse>> {
        let (start, found) = candidates(&text.to_string(), offset);
        let range = Range::new(
            text.offset_to_position(start),
            text.offset_to_position(offset),
        );
        let items = found
            .into_iter()
            .map(|label| CompletionItem {
                kind: Some(CompletionItemKind::TEXT),
                text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                    range,
                    new_text: label.clone(),
                })),
                label,
                ..Default::default()
            })
            .collect();
        Task::ready(Ok(CompletionResponse::Array(items)))
    }

    fn is_completion_trigger(&self, _: usize, new_text: &str, _: &mut App) -> bool {
        new_text.chars().all(word) && !new_text.is_empty()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn offers_longer_words_of_the_file() {
        let text = "apple apply 日本語 ap";
        assert_eq!(
            super::candidates(text, text.len()),
            (text.len() - 2, vec!["apple".into(), "apply".into()])
        );
        assert!(super::candidates("a ", 2).1.is_empty());
    }
}
