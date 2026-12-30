//! Markdown の先頭の階層の位置と見出し（PV1）。プレビューのスクロールに使う。

use markdown::{mdast::Node, ParseOptions};

/// 先頭の階層の区画。
#[derive(Debug)]
pub struct Block {
    /// 始まりの行（0始まり）。
    pub line: usize,
    /// 見出しの場合の、アンカーの名前。
    pub anchor: Option<String>,
}

/// 見出しの文字から、今の版（rehype-slug）と同じ規則でアンカーの名前を作る。
fn slug(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

pub fn blocks(text: &str) -> Vec<Block> {
    // 区画の数は、表示の部品の区切り方にそろえる（front matter は特別に扱わない）。
    let Ok(Node::Root(root)) = markdown::to_mdast(text, &ParseOptions::gfm()) else {
        return Vec::new();
    };
    let mut used = std::collections::HashMap::<String, usize>::new();
    root.children
        .iter()
        .map(|node| {
            let anchor = matches!(node, Node::Heading(_)).then(|| {
                let name = slug(&node.to_string());
                let count = used.entry(name.clone()).or_insert(0);
                *count += 1;
                match *count {
                    1 => name,
                    n => format!("{name}-{}", n - 1),
                }
            });
            Block {
                line: node.position().map_or(0, |at| at.start.line - 1),
                anchor,
            }
        })
        .collect()
}

/// `line` を含む区画の番号。
pub fn block_at(blocks: &[Block], line: usize) -> usize {
    blocks
        .partition_point(|block| block.line <= line)
        .saturating_sub(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_blocks_by_line_and_headings_by_anchor() {
        let found = blocks("# Hello, World!\n\ntext\nmore\n\n## 見出し `a_b`\n\n## 見出し `a_b`\n");
        let anchors: Vec<_> = found.iter().map(|block| block.anchor.as_deref()).collect();
        assert_eq!(
            anchors,
            [
                Some("hello-world"),
                None,
                Some("見出し-a_b"),
                Some("見出し-a_b-1")
            ]
        );
        assert_eq!(block_at(&found, 0), 0);
        assert_eq!(block_at(&found, 3), 1);
        assert_eq!(block_at(&found, 99), 3);
    }
}
