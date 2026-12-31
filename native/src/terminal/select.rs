//! 選択とコピー。画面の部品に依存しないので、単独でテストできる。

use libghostty_vt::{
    error::Result,
    fmt::Formatter,
    grid_ref::TrackedGridRef,
    point::{Coordinate, Point},
    selection::Selection,
    Terminal,
};

/// ドラッグの始点。出力やスクロールで行が動いても追従する。
pub struct Anchor(TrackedGridRef<'static>);

/// 表示中の範囲の (列, 行)。
pub type Cell = (u16, u32);

fn viewport(cell: Cell) -> Point {
    Point::Viewport(Coordinate {
        x: cell.0,
        y: cell.1,
    })
}

pub fn anchor(terminal: &Terminal<'static>, cell: Cell) -> Result<Anchor> {
    terminal.track_grid_ref(viewport(cell)).map(Anchor)
}

pub fn clear(terminal: &Terminal<'_>) {
    let _ = terminal.set_selection(None);
}

/// 始点から `head` までを選択する。
pub fn drag(terminal: &Terminal<'static>, anchor: &Anchor, head: Cell) -> Result<()> {
    let Some(start) = anchor.0.snapshot(terminal)? else {
        clear(terminal);
        return Ok(());
    };
    let end = terminal.grid_ref(viewport(head))?;
    terminal.set_selection(Some(Selection::new(terminal, start, end, false)))?;
    Ok(())
}

/// ダブルクリックは単語、3回は行。
pub fn expand(terminal: &Terminal<'_>, cell: Cell, clicks: usize) -> Result<()> {
    let at = terminal.grid_ref(viewport(cell))?;
    let selection = if clicks == 2 {
        terminal.select_word(at).finish()?
    } else {
        terminal.select_line(at).finish()?
    };
    terminal.set_selection(selection)?;
    Ok(())
}

pub fn all(terminal: &Terminal<'_>) -> Result<()> {
    let selection = terminal.select_all()?;
    terminal.set_selection(selection)?;
    Ok(())
}

/// 選択中の文字列。折り返した行はつなぎ、行末の空白は落とす。
pub fn text(terminal: &Terminal<'_>) -> Result<Option<String>> {
    let Some(selection) = terminal.selection()? else {
        return Ok(None);
    };
    let mut formatter = Formatter::new(terminal)?;
    formatter.set_unwrap(true)?.set_trim(true)?;
    formatter.set_selection(Some(selection))?;
    let bytes = formatter.format_alloc(None)?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    Ok((!text.is_empty()).then_some(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terminal(output: &str) -> Terminal<'static> {
        let mut terminal = Terminal::new(10, 4).unwrap();
        terminal.vt_write(output.as_bytes());
        terminal
    }

    #[test]
    fn copies_dragged_text_across_lines_and_wide_characters() {
        let terminal = terminal("hello\r\n日本語 ok");
        let start = anchor(&terminal, (0, 0)).unwrap();
        drag(&terminal, &start, (5, 1)).unwrap();
        assert_eq!(text(&terminal).unwrap().as_deref(), Some("hello\n日本語"));
    }

    #[test]
    fn joins_wrapped_lines_and_selects_words() {
        let terminal = terminal("abcdefghijKLM\r\nfoo bar");
        let start = anchor(&terminal, (0, 0)).unwrap();
        drag(&terminal, &start, (2, 1)).unwrap();
        assert_eq!(text(&terminal).unwrap().as_deref(), Some("abcdefghijKLM"));
        expand(&terminal, (5, 2), 2).unwrap();
        assert_eq!(text(&terminal).unwrap().as_deref(), Some("bar"));
        clear(&terminal);
        assert_eq!(text(&terminal).unwrap(), None);
    }
}
