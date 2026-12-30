//! ファイルの移動の履歴（戻る／進む）と、閉じたタブ（NV-02）。

use std::path::{Path, PathBuf};

const MAX_HISTORY: usize = 50;
const MAX_CLOSED: usize = 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Location {
    pub path: PathBuf,
    pub line: u32,
    pub column: u32,
}

#[derive(Default)]
pub struct History {
    entries: Vec<Location>,
    at: usize,
    closed: Vec<PathBuf>,
}

impl History {
    /// 同じファイルの同じ行は積まない。戻った後に開くと、先の分は捨てる。
    pub fn push(&mut self, location: Location) {
        if let Some(current) = self.entries.get(self.at) {
            if current.path == location.path && current.line == location.line {
                return;
            }
            self.entries.truncate(self.at + 1);
        }
        self.entries.push(location);
        if self.entries.len() > MAX_HISTORY {
            self.entries.remove(0);
        }
        self.at = self.entries.len() - 1;
    }

    pub fn step(&mut self, forward: bool) -> Option<Location> {
        let next = match forward {
            true => self.at + 1,
            false => self.at.checked_sub(1)?,
        };
        let found = self.entries.get(next)?.clone();
        self.at = next;
        Some(found)
    }

    pub fn close(&mut self, path: PathBuf) {
        self.closed.retain(|seen| *seen != path);
        self.closed.push(path);
        if self.closed.len() > MAX_CLOSED {
            self.closed.remove(0);
        }
    }

    pub fn reopen(&mut self) -> Option<PathBuf> {
        self.closed.pop()
    }

    /// 名前の変更と移動に追従する。
    pub fn rename(&mut self, from: &Path, to: &Path) {
        let paths = self
            .entries
            .iter_mut()
            .map(|entry| &mut entry.path)
            .chain(self.closed.iter_mut());
        for path in paths {
            if let Ok(rest) = path.strip_prefix(from) {
                *path = match rest.as_os_str().is_empty() {
                    true => to.to_path_buf(),
                    false => to.join(rest),
                };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(path: &str, line: u32) -> Location {
        Location {
            path: path.into(),
            line,
            column: 1,
        }
    }

    #[test]
    fn goes_back_and_forward_and_drops_the_branch() {
        let mut history = History::default();
        for location in [at("/a", 1), at("/b", 1), at("/b", 1), at("/c", 1)] {
            history.push(location);
        }
        assert_eq!(history.step(false), Some(at("/b", 1)));
        assert_eq!(history.step(false), Some(at("/a", 1)));
        assert_eq!(history.step(false), None);
        assert_eq!(history.step(true), Some(at("/b", 1)));
        history.push(at("/d", 1));
        assert_eq!(history.step(true), None);
        assert_eq!(history.step(false), Some(at("/b", 1)));
    }

    #[test]
    fn follows_renames() {
        let mut history = History::default();
        history.push(at("/old/a", 2));
        history.close("/old/b".into());
        history.rename(Path::new("/old"), Path::new("/new"));
        assert_eq!(history.reopen(), Some("/new/b".into()));
        history.push(at("/x", 1));
        assert_eq!(history.step(false), Some(at("/new/a", 2)));
    }
}
