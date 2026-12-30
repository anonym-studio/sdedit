//! クリックした場所のリンク。OSC 8 のリンクと、画面の文字の URL を扱う。
//!
//! 端末の出力は信用できないため、開くのは `http` と `https` だけにする。
//! 行をまたぐ URL は扱わない。

use std::path::{Path, PathBuf};

use libghostty_vt::{
    point::{Coordinate, Point},
    screen::CellWide,
    Terminal,
};

use super::select::Cell;

fn allowed(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Url(String),
    /// 画面の文字のパス。行と列は1始まり。
    File {
        path: PathBuf,
        line: u32,
        column: u32,
    },
}

impl Target {
    /// 開く前に示す行き先。
    pub fn label(&self) -> String {
        match self {
            Self::Url(url) => url.clone(),
            Self::File { path, line, column } => format!("{}:{line}:{column}", path.display()),
        }
    }
}

pub struct Link {
    pub target: Target,
    /// 表示している行の中の、最初と最後の列。
    pub cols: (u16, u16),
}

/// `path`、`path:行`、`path:行:列` を読む。区切りを含むか、拡張子と行番号があるものだけ。
fn file(text: &str, cwd: &Path) -> Option<Target> {
    let mut parts = text.splitn(4, ':');
    let name = parts.next().filter(|name| !name.is_empty())?;
    let mut number = || parts.next().and_then(|part| part.parse::<u32>().ok());
    let line = number();
    let column = line.and_then(|_| number());
    if !name.contains('/') && !(name.contains('.') && line.is_some()) {
        return None;
    }
    let path = cwd.join(name);
    // 存在するファイルだけをリンクにする。
    path.is_file().then(|| Target::File {
        path,
        line: line.unwrap_or(1).max(1),
        column: column.unwrap_or(1).max(1),
    })
}

fn uri_at(terminal: &Terminal<'_>, point: Point) -> Option<String> {
    let mut uri = [0u8; 2048];
    match terminal.grid_ref(point).ok()?.hyperlink_uri(&mut uri) {
        Ok(length @ 1..) => Some(String::from_utf8_lossy(&uri[..length]).into_owned()),
        _ => None,
    }
}

pub fn at(terminal: &Terminal<'_>, cell: Cell, cols: u16, cwd: &Path) -> Option<Link> {
    let point = |x| Point::Viewport(Coordinate { x, y: cell.1 });
    if let Some(url) = uri_at(terminal, point(cell.0)) {
        let same = |x: &u16| uri_at(terminal, point(*x)).as_deref() == Some(url.as_str());
        let first = (0..cell.0).rev().take_while(same).last().unwrap_or(cell.0);
        let last = (cell.0 + 1..cols).take_while(same).last().unwrap_or(cell.0);
        return allowed(&url).then_some(Link {
            target: Target::Url(url),
            cols: (first, last),
        });
    }
    // 行の文字を、列の番号と一緒に並べる。空白と引用符などは区切りにする。
    let line: Vec<(u16, char)> = (0..cols)
        .filter_map(|x| {
            let at = terminal.grid_ref(point(x)).ok()?;
            if at.cell().ok()?.wide().ok()? == CellWide::SpacerTail {
                return None;
            }
            let mut text = [' '; 8];
            let length = at.graphemes(&mut text).unwrap_or(0);
            let first = if length == 0 { ' ' } else { text[0] };
            let delimiter = first.is_whitespace() || matches!(first, '<' | '>' | '"' | '\'' | '`');
            Some((x, if delimiter { ' ' } else { first }))
        })
        .collect();
    let word = line.split(|(_, c)| *c == ' ').find(|word| {
        word.first().is_some_and(|first| first.0 <= cell.0)
            && word.last().is_some_and(|last| last.0 >= cell.0)
    })?;
    let text: String = word.iter().map(|(_, c)| c).collect();
    let found = |start: usize, part: &str, target: Target| {
        let start = text[..start].chars().count();
        let first = word[start].0;
        let last = word[start + part.chars().count() - 1].0;
        (first <= cell.0 && cell.0 <= last).then_some(Link {
            target,
            cols: (first, last),
        })
    };
    if let Some(start) = text.find("https://").or_else(|| text.find("http://")) {
        // URL は ASCII の範囲まで。文の区切りや閉じ括弧は含めない。
        let ascii = text[start..]
            .split(|c: char| !c.is_ascii_graphic())
            .next()
            .unwrap_or_default();
        let url = ascii.trim_end_matches(['.', ',', ';', ':', '!', '?', ']', '}']);
        let url = match url.strip_suffix(')') {
            Some(rest) if !rest.contains('(') => rest,
            _ => url,
        };
        return found(start, url, Target::Url(url.to_owned()));
    }
    let part = text
        .trim_start_matches(['(', '[', '{'])
        .trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '}']);
    let start = text.find(part)?;
    let target = file(part, cwd)?;
    found(start, part, target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_web_links_only() {
        let mut terminal = Terminal::new(60, 4).unwrap();
        terminal.vt_write(
            "日本語 (https://example.com/a?b=1). 次\r\n\x1b]8;;https://example.org/\x07ここ\x1b]8;;\x07\r\n\x1b]8;;file:///etc/hosts\x07hosts\x1b]8;;\x07"
                .as_bytes(),
        );
        let found = |cell| {
            at(&terminal, cell, 60, Path::new("/nowhere"))
                .map(|link| (link.target.label(), link.cols))
        };
        // 「日本語 (」の後の8列目から。
        assert_eq!(
            found((10, 0)),
            Some(("https://example.com/a?b=1".to_owned(), (8, 32)))
        );
        assert_eq!(found((0, 0)), None);
        assert_eq!(found((33, 0)), None);
        assert_eq!(
            found((1, 1)),
            Some(("https://example.org/".to_owned(), (0, 3)))
        );
        assert_eq!(found((1, 2)), None);
    }

    #[test]
    fn finds_existing_files_with_positions() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("src")).unwrap();
        std::fs::write(dir.path().join("src/main.rs"), "").unwrap();
        std::fs::write(dir.path().join("note.md"), "").unwrap();
        let mut terminal = Terminal::new(60, 3).unwrap();
        terminal.vt_write(b"--> src/main.rs:12:5\r\n(see note.md:3) note.md\r\nsrc/none.rs");
        let found = |cell| at(&terminal, cell, 60, dir.path()).map(|link| (link.target, link.cols));
        let file = |name: &str, line, column| Target::File {
            path: dir.path().join(name),
            line,
            column,
        };
        assert_eq!(found((6, 0)), Some((file("src/main.rs", 12, 5), (4, 19))));
        assert_eq!(found((5, 1)), Some((file("note.md", 3, 1), (5, 13))));
        // 行番号のない、区切りのない名前と、存在しないファイルはリンクにしない。
        assert_eq!(found((18, 1)), None);
        assert_eq!(found((2, 2)), None);
    }
}
