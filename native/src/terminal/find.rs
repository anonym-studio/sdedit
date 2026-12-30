//! 端末の検索。libghostty の検索を使い、見つけた場所を選択して示す。

use crate::i18n::tr;
use libghostty_vt::{error::Result, search::Search, Terminal};

use super::select;

pub struct Find {
    search: Search<'static>,
    pub query: String,
    /// 「何件目/全件数」。新しい方から数える。
    pub status: String,
}

impl Find {
    pub fn new(terminal: &Terminal<'static>) -> Result<Self> {
        Ok(Self {
            search: Search::new(terminal)?,
            query: String::new(),
            status: String::new(),
        })
    }

    /// 検索語を変えて、いちばん新しい一致を選ぶ。
    pub fn set(&mut self, terminal: &mut Terminal<'static>, query: String) -> Result<()> {
        self.query = query;
        self.status.clear();
        select::clear(terminal);
        self.search.set_needle(terminal, self.query.as_bytes())?;
        if !self.query.is_empty() {
            self.step(terminal, false)?;
        }
        Ok(())
    }

    /// 次の一致へ移る。`newer` でなければ古い方へ進む。端は反対側へ回る。
    pub fn step(&mut self, terminal: &Terminal<'static>, newer: bool) -> Result<()> {
        if self.query.is_empty() {
            return Ok(());
        }
        // 検索の後に届いた出力も対象にする。
        self.search.run(terminal)?;
        let total = self.search.total_matches()?;
        let found = if newer {
            self.search.select_prev(terminal)?
        } else {
            self.search.select_next(terminal)?
        };
        self.status = match found {
            Some(found) => {
                let index = found.index()?;
                terminal.set_selection(Some(found.selection()?))?;
                format!("{}/{total}", index + 1)
            }
            None => tr("No matches", "0件").into(),
        };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_matches_from_newest_including_scrollback() {
        let mut terminal = Terminal::new(20, 2).unwrap();
        terminal.vt_write("Error 1\r\nok\r\n日本語 error 2\r\nend".as_bytes());
        let mut find = Find::new(&terminal).unwrap();
        find.set(&mut terminal, "error".into()).unwrap();
        assert_eq!(find.status, "1/2");
        assert_eq!(select::text(&terminal).unwrap().as_deref(), Some("error"));
        find.step(&terminal, false).unwrap();
        assert_eq!(find.status, "2/2");
        // 大文字と小文字は区別しない。
        assert_eq!(select::text(&terminal).unwrap().as_deref(), Some("Error"));
        find.set(&mut terminal, "日本".into()).unwrap();
        assert_eq!(find.status, "1/1");
        find.set(&mut terminal, "none".into()).unwrap();
        assert_eq!(find.status, "0件");
        assert_eq!(select::text(&terminal).unwrap(), None);
    }
}
