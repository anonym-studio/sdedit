//! クリックした場所のリンク。OSC 8 のリンクと、画面の文字の URL を扱う。
//!
//! 端末の出力は信用できないため、開くのは `http` と `https` だけにする。
//! 行をまたぐ URL は扱わない。

use libghostty_vt::{
    point::{Coordinate, Point},
    screen::CellWide,
    Terminal,
};

use super::select::Cell;

fn allowed(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

pub struct Link {
    pub url: String,
    /// 表示している行の中の、最初と最後の列。
    pub cols: (u16, u16),
}

fn uri_at(terminal: &Terminal<'_>, point: Point) -> Option<String> {
    let mut uri = [0u8; 2048];
    match terminal.grid_ref(point).ok()?.hyperlink_uri(&mut uri) {
        Ok(length @ 1..) => Some(String::from_utf8_lossy(&uri[..length]).into_owned()),
        _ => None,
    }
}

pub fn at(terminal: &Terminal<'_>, cell: Cell, cols: u16) -> Option<Link> {
    let point = |x| Point::Viewport(Coordinate { x, y: cell.1 });
    if let Some(url) = uri_at(terminal, point(cell.0)) {
        let same = |x: &u16| uri_at(terminal, point(*x)).as_deref() == Some(url.as_str());
        let first = (0..cell.0).rev().take_while(same).last().unwrap_or(cell.0);
        let last = (cell.0 + 1..cols).take_while(same).last().unwrap_or(cell.0);
        return allowed(&url).then_some(Link {
            url,
            cols: (first, last),
        });
    }
    // 行の文字を、列の番号と一緒に並べる。URL に使えない文字は区切りにする。
    let line: Vec<(u16, char)> = (0..cols)
        .filter_map(|x| {
            let at = terminal.grid_ref(point(x)).ok()?;
            if at.cell().ok()?.wide().ok()? == CellWide::SpacerTail {
                return None;
            }
            let mut text = [' '; 8];
            let length = at.graphemes(&mut text).unwrap_or(0);
            let first = if length == 0 { ' ' } else { text[0] };
            let usable = first.is_ascii_graphic() && !matches!(first, '<' | '>' | '"' | '\'' | '`');
            Some((x, if usable { first } else { ' ' }))
        })
        .collect();
    line.split(|(_, c)| *c == ' ')
        .find(|word| {
            word.first().is_some_and(|first| first.0 <= cell.0)
                && word.last().is_some_and(|last| last.0 >= cell.0)
        })
        .and_then(|word| {
            let text: String = word.iter().map(|(_, c)| c).collect();
            let start = text.find("https://").or_else(|| text.find("http://"))?;
            // 文の区切りや閉じ括弧は URL に含めない。
            let url = text[start..].trim_end_matches(['.', ',', ';', ':', '!', '?', ']', '}']);
            let url = match url.strip_suffix(')') {
                Some(rest) if !rest.contains('(') => rest,
                _ => url,
            };
            // URL は ASCII だけなので、文字数がそのまま列の数になる。
            let first = word[0].0 + start as u16;
            let last = first + url.len() as u16 - 1;
            (first <= cell.0 && cell.0 <= last).then(|| Link {
                url: url.to_owned(),
                cols: (first, last),
            })
        })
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
        let found = |cell| at(&terminal, cell, 60).map(|link| (link.url, link.cols));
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
}
