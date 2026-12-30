//! クリックした場所のリンク。OSC 8 のリンクと、画面の文字の URL を扱う。
//!
//! 端末の出力は信用できないため、開くのは `http` と `https` だけにする。
//! 折り返した行は1行として読む（8行まで、表示している範囲）。引用符で囲んだパスは、空白を含んでよい。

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
/// 引用符で囲んだ名前は、拡張子があれば行番号がなくてもよい。
fn file(text: &str, quoted: bool, cwd: &Path) -> Option<Target> {
    let mut parts = text.splitn(4, ':');
    let name = parts.next().filter(|name| !name.is_empty())?;
    let mut number = || parts.next().and_then(|part| part.parse::<u32>().ok());
    let line = number();
    let column = line.and_then(|_| number());
    if !name.contains('/') && !(name.contains('.') && (quoted || line.is_some())) {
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

/// 折り返しをたどる行数の上限。
const WRAPPED_ROWS: u32 = 8;

/// 1文字と、その列と行。
type Placed = (u16, u32, char);

/// `row` を含む、折り返した1行分の文字を並べる。
fn logical_line(terminal: &Terminal<'_>, row: u32, cols: u16) -> Vec<Placed> {
    let flags = |y| {
        let at = terminal
            .grid_ref(Point::Viewport(Coordinate { x: 0, y }))
            .ok()?;
        let row = at.row().ok()?;
        Some((
            row.is_wrap_continuation().unwrap_or(false),
            row.is_wrapped().unwrap_or(false),
        ))
    };
    let (mut first, mut last) = (row, row);
    while first > 0 && row - first < WRAPPED_ROWS && flags(first).is_some_and(|flags| flags.0) {
        first -= 1;
    }
    while last - row < WRAPPED_ROWS
        && flags(last).is_some_and(|flags| flags.1)
        && flags(last + 1).is_some()
    {
        last += 1;
    }
    let mut line = Vec::new();
    for y in first..=last {
        for x in 0..cols {
            let Ok(at) = terminal.grid_ref(Point::Viewport(Coordinate { x, y })) else {
                continue;
            };
            let wide = at.cell().and_then(|cell| cell.wide());
            // 全角の2列目と、行末に収まらず送った全角の空きは、文字にしない。
            if matches!(
                wide,
                Ok(CellWide::SpacerTail | CellWide::SpacerHead) | Err(_)
            ) {
                continue;
            }
            let mut text = ['\0'; 8];
            let length = at.graphemes(&mut text).unwrap_or(0);
            line.push((x, y, if length == 0 { ' ' } else { text[0] }));
        }
    }
    line
}

/// `line` の `start..=end` が `cell` を含めば、`cell` の行の列の範囲でリンクにする。
fn link(line: &[Placed], start: usize, end: usize, cell: Cell, target: Target) -> Option<Link> {
    let part = line.get(start..=end)?;
    part.iter()
        .any(|(x, y, _)| *y == cell.1 && *x == cell.0)
        .then(|| {
            let mut row = part.iter().filter(|(_, y, _)| *y == cell.1).map(|at| at.0);
            let first = row.next().unwrap_or(cell.0);
            Link {
                target,
                cols: (first, row.next_back().unwrap_or(first)),
            }
        })
}

/// 引用符で囲んだパスか URL。存在しないファイルはリンクにしないので、文中の引用符は影響しない。
fn quoted(line: &[Placed], cell: Cell, cwd: &Path) -> Option<Link> {
    line.iter().enumerate().find_map(|(open, (_, _, quote))| {
        if !matches!(quote, '"' | '\'') {
            return None;
        }
        let close = open + 1 + line[open + 1..].iter().position(|at| at.2 == *quote)?;
        let inner: String = line[open + 1..close].iter().map(|at| at.2).collect();
        let suffix: String = line[close + 1..]
            .iter()
            .map(|at| at.2)
            .take_while(|c| *c == ':' || c.is_ascii_digit())
            .collect();
        let suffix = suffix.trim_end_matches(':');
        let target = if allowed(&inner) {
            Target::Url(inner)
        } else {
            file(&format!("{inner}{suffix}"), true, cwd)?
        };
        link(line, open, close + suffix.len(), cell, target)
    })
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
    let line = logical_line(terminal, cell.1, cols);
    if let Some(found) = quoted(&line, cell, cwd) {
        return Some(found);
    }
    // 空白と引用符などを区切りにして、指している語を取り出す。
    let delimiter = |c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'' | '`');
    let at = line.iter().position(|at| (at.0, at.1) == cell)?;
    if delimiter(line[at].2) {
        return None;
    }
    let begin = line[..at]
        .iter()
        .rposition(|at| delimiter(at.2))
        .map_or(0, |found| found + 1);
    let end = line[at..]
        .iter()
        .position(|at| delimiter(at.2))
        .map_or(line.len(), |found| at + found);
    let text: String = line[begin..end].iter().map(|at| at.2).collect();
    let found = |start: usize, part: &str, target: Target| {
        let start = begin + text[..start].chars().count();
        link(&line, start, start + part.chars().count() - 1, cell, target)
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
    let target = file(part, false, cwd)?;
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

    #[test]
    fn follows_wrapped_lines_and_quoted_names() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("my dir")).unwrap();
        std::fs::write(dir.path().join("my dir/a file.txt"), "").unwrap();
        let mut terminal = Terminal::new(12, 8).unwrap();
        terminal.vt_write(b"'my dir/a file.txt':3\r\nhttps://example.com/long/path\r\nit's here");
        let found =
            |cell| at(&terminal, cell, 12, dir.path()).map(|link| (link.target.label(), link.cols));
        let file = format!("{}:3:1", dir.path().join("my dir/a file.txt").display());
        assert_eq!(found((4, 0)), Some((file.clone(), (0, 11))));
        assert_eq!(found((2, 1)), Some((file, (0, 8))));
        let url = "https://example.com/long/path".to_owned();
        assert_eq!(found((3, 2)), Some((url.clone(), (0, 11))));
        assert_eq!(found((1, 4)), Some((url, (0, 4))));
        assert_eq!(found((6, 5)), None);
    }
}
