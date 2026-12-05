//! AG-05 / AG-04: 端末間操作（list / split / send --enter）の権限、タブ名、接続元 PID 検証を管理する

use sdedit_control::TerminalSummary;
use std::{
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::Instant,
};

const MAX_TITLE_CHARS: usize = 120;
const MAX_LIST_ENTRIES: usize = 256;

pub struct TerminalControl {
    enabled: AtomicBool,
    enter_allowed: Mutex<HashSet<String>>,
    titles: Mutex<HashMap<String, (String, bool)>>,
    statuses: Mutex<HashMap<String, (String, Instant)>>,
}

impl Default for TerminalControl {
    fn default() -> Self {
        Self {
            // 設計書 §8 の方針どおり初期値は有効（Enter 送信はタブごとの個別許可が必須）
            enabled: AtomicBool::new(true),
            enter_allowed: Mutex::new(HashSet::new()),
            titles: Mutex::new(HashMap::new()),
            statuses: Mutex::new(HashMap::new()),
        }
    }
}

fn sanitize_title(raw: &str) -> String {
    raw.chars()
        .filter(|ch| !ch.is_control())
        .take(MAX_TITLE_CHARS)
        .collect::<String>()
        .trim()
        .to_owned()
}

impl TerminalControl {
    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Acquire)
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled.store(enabled, Ordering::Release);
    }

    pub fn is_enter_allowed(&self, session_id: &str) -> bool {
        self.enter_allowed
            .lock()
            .map(|set| set.contains(session_id))
            .unwrap_or(false)
    }

    pub fn set_enter_allowed(&self, session_id: &str, allow: bool) {
        if let Ok(mut set) = self.enter_allowed.lock() {
            if allow {
                set.insert(session_id.to_owned());
            } else {
                set.remove(session_id);
            }
        }
    }

    pub fn set_title(&self, session_id: &str, title: &str, is_custom: bool) {
        let clean = sanitize_title(title);
        if let Ok(mut map) = self.titles.lock() {
            if clean.is_empty() {
                map.remove(session_id);
            } else {
                map.insert(session_id.to_owned(), (clean, is_custom));
            }
        }
    }

    pub fn set_status(&self, session_id: &str, state: &str) {
        if !matches!(
            state,
            "idle" | "running" | "waiting" | "completed" | "error"
        ) {
            return;
        }
        if let Ok(mut map) = self.statuses.lock() {
            if map
                .get(session_id)
                .is_some_and(|(current, _)| current == state)
            {
                return;
            }
            map.insert(session_id.to_owned(), (state.to_owned(), Instant::now()));
        }
    }

    /// `send` を受け付けた時に呼ぶ。Enter を送る場合は、画面の反映を待たずに「実行中」にする。
    /// 直後の `wsctl wait` が、前の状態で戻らないようにする
    pub fn accept_send(&self, session_id: &str, enter: bool) {
        if enter {
            self.set_status(session_id, "running");
        }
    }

    pub fn remove_session(&self, session_id: &str) {
        if let Ok(mut set) = self.enter_allowed.lock() {
            set.remove(session_id);
        }
        if let Ok(mut map) = self.titles.lock() {
            map.remove(session_id);
        }
        if let Ok(mut map) = self.statuses.lock() {
            map.remove(session_id);
        }
    }

    pub fn clear_sessions(&self) {
        if let Ok(mut set) = self.enter_allowed.lock() {
            set.clear();
        }
        if let Ok(mut map) = self.titles.lock() {
            map.clear();
        }
        if let Ok(mut map) = self.statuses.lock() {
            map.clear();
        }
    }

    pub fn list_terminals(&self, active_ids: &[String]) -> Vec<TerminalSummary> {
        let titles = self.titles.lock().ok();
        let allowed = self.enter_allowed.lock().ok();
        let statuses = self.statuses.lock().ok();
        let mut ids: Vec<&String> = active_ids.iter().collect();
        ids.sort();
        ids.into_iter()
            .take(MAX_LIST_ENTRIES)
            .map(|id| {
                let title = titles
                    .as_ref()
                    .and_then(|map| map.get(id))
                    .map(|(title, _)| title.clone())
                    .unwrap_or_else(|| "Terminal".into());
                let allow_enter = allowed.as_ref().is_some_and(|set| set.contains(id));
                let (state, elapsed_secs) = statuses
                    .as_ref()
                    .and_then(|map| map.get(id))
                    .map(|(state, since)| (state.clone(), since.elapsed().as_secs()))
                    .unwrap_or_else(|| ("running".into(), 0));
                TerminalSummary {
                    id: id.clone(),
                    title,
                    allow_enter,
                    state: Some(state),
                    elapsed_secs: Some(elapsed_secs),
                }
            })
            .collect()
    }

    pub fn get_status(
        &self,
        active_ids: &[String],
        session_id: &str,
    ) -> Result<TerminalSummary, String> {
        if !active_ids.iter().any(|id| id == session_id) {
            return Err("Terminal session has ended or does not exist.".into());
        }
        let title = self
            .titles
            .lock()
            .ok()
            .and_then(|map| map.get(session_id).map(|(title, _)| title.clone()))
            .unwrap_or_else(|| "Terminal".into());
        let allow_enter = self.is_enter_allowed(session_id);
        let (state, elapsed_secs) = self
            .statuses
            .lock()
            .ok()
            .and_then(|map| {
                map.get(session_id)
                    .map(|(state, since)| (state.clone(), since.elapsed().as_secs()))
            })
            .unwrap_or_else(|| ("running".into(), 0));
        Ok(TerminalSummary {
            id: session_id.to_owned(),
            title,
            allow_enter,
            state: Some(state),
            elapsed_secs: Some(elapsed_secs),
        })
    }

    pub fn resolve_by_title(&self, active_ids: &[String], query: &str) -> Result<String, String> {
        let needle = sanitize_title(query);
        if needle.is_empty() {
            return Err("Specify a non-empty terminal title.".into());
        }
        let titles = self.titles.lock().map_err(|error| error.to_string())?;
        let matches: Vec<&String> = active_ids
            .iter()
            .filter(|id| {
                titles.get(*id).is_some_and(|(title, is_custom)| {
                    *is_custom && title.eq_ignore_ascii_case(&needle)
                })
            })
            .collect();
        match matches.len() {
            0 => Err(format!("No named terminal matches \"{needle}\". Name a terminal from its context menu or specify its pane ID.")),
            1 => Ok(matches[0].clone()),
            _ => Err(format!(
                "Multiple active terminals match title \"{needle}\". Specify a pane ID instead."
            )),
        }
    }
}

/// 接続元プロセスの PID から親プロセスをたどり、稼働中の sdedit 端末セッションを特定する
pub fn resolve_sender_session(
    client_pid: Option<u32>,
    sessions: &[(String, u32)],
) -> Option<String> {
    let pid = client_pid?;
    resolve_sender_with_lookup(pid, sessions, parent_pid)
}

pub(crate) fn resolve_sender_with_lookup(
    start_pid: u32,
    sessions: &[(String, u32)],
    mut lookup_ppid: impl FnMut(u32) -> Option<u32>,
) -> Option<String> {
    if start_pid == 0 || sessions.is_empty() {
        return None;
    }
    let mut current = start_pid;
    let mut visited = HashSet::new();
    for _ in 0..32 {
        if !visited.insert(current) {
            break;
        }
        if let Some((id, _)) = sessions.iter().find(|(_, shell_pid)| *shell_pid == current) {
            return Some(id.clone());
        }
        match lookup_ppid(current) {
            Some(parent) if parent > 1 && parent != current => current = parent,
            _ => break,
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn parent_pid(pid: u32) -> Option<u32> {
    let pid = libc::pid_t::try_from(pid).ok()?;
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let expected = std::mem::size_of::<libc::proc_bsdinfo>();
    let bytes = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            (&mut info as *mut libc::proc_bsdinfo).cast(),
            i32::try_from(expected).ok()?,
        )
    };
    if bytes != i32::try_from(expected).ok()? || info.pbi_pid != pid as u32 {
        return None;
    }
    (info.pbi_ppid > 0).then_some(info.pbi_ppid)
}

#[cfg(target_os = "linux")]
fn parent_pid(pid: u32) -> Option<u32> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // コマンド名に括弧や空白が含まれ得るため最後の ')' の後ろからフィールドを読む
    let rest = stat.rsplit_once(')')?.1;
    let mut fields = rest.split_whitespace();
    let _state = fields.next()?;
    fields.next()?.parse().ok()
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn parent_pid(_pid: u32) -> Option<u32> {
    None
}

/// 乱数で 32 文字 hex のセッション ID を生成する（split の事前割り当て用）
pub fn generate_session_id() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut out = String::with_capacity(32);
    for salt in 0u64..2 {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u64(salt);
        hasher.write_u32(std::process::id());
        out.push_str(&format!("{:016x}", hasher.finish()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traces_ancestor_pids_to_matching_terminal_session() {
        let sessions = vec![("pane-1".into(), 100), ("pane-2".into(), 200)];
        let tree = HashMap::from([(300u32, 250u32), (250, 200), (200, 1), (999, 1)]);
        assert_eq!(
            resolve_sender_with_lookup(300, &sessions, |pid| tree.get(&pid).copied()),
            Some("pane-2".into())
        );
        assert_eq!(
            resolve_sender_with_lookup(999, &sessions, |pid| tree.get(&pid).copied()),
            None
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn reads_parent_pid_from_proc_info() {
        assert_eq!(
            parent_pid(std::process::id()),
            Some(unsafe { libc::getppid() } as u32)
        );
    }

    #[test]
    fn lists_sanitized_titles_and_resolves_unique_title_only() {
        let control = TerminalControl::default();
        control.set_title("a", "agent\x1b[31m-1\n", true);
        control.set_title("b", "Agent-2", true);
        control.set_title("c", "agent-2", true);
        control.set_enter_allowed("a", true);

        let active = vec!["a".into(), "b".into(), "c".into()];
        let list = control.list_terminals(&active);
        assert_eq!(list[0].title, "agent[31m-1");
        assert!(list[0].allow_enter);
        assert!(!list[1].allow_enter);

        assert_eq!(
            control.resolve_by_title(&active, "agent[31m-1").unwrap(),
            "a"
        );
        assert!(control.resolve_by_title(&active, "agent-2").is_err());
        assert!(control.resolve_by_title(&active, "missing").is_err());

        control.remove_session("a");
        assert!(!control.is_enter_allowed("a"));
    }

    #[test]
    fn lists_terminals_beyond_the_old_sixty_four_entry_limit() {
        let control = TerminalControl::default();
        let active: Vec<String> = (0..65).map(|index| format!("pane-{index:03}")).collect();
        assert_eq!(control.list_terminals(&active).len(), 65);
    }

    #[test]
    fn only_explicit_names_are_send_targets() {
        let control = TerminalControl::default();
        let active = vec!["a".into()];
        control.set_title("a", "agent · /tmp", false);
        assert_eq!(control.list_terminals(&active)[0].title, "agent · /tmp");
        assert!(control.resolve_by_title(&active, "agent · /tmp").is_err());
        control.set_title("a", "agent", true);
        assert_eq!(control.resolve_by_title(&active, "AGENT").unwrap(), "a");
        control.set_title("a", "agent · /tmp", false);
        assert!(control.resolve_by_title(&active, "agent").is_err());
    }

    #[test]
    fn sending_enter_replaces_the_previous_state_at_once() {
        let control = TerminalControl::default();
        let ids = vec!["a".to_owned()];
        let state = |control: &TerminalControl| control.get_status(&ids, "a").unwrap().state;
        control.set_status("a", "completed");
        control.accept_send("a", false);
        assert_eq!(state(&control).as_deref(), Some("completed"));
        control.accept_send("a", true);
        assert_eq!(state(&control).as_deref(), Some("running"));
        control.set_status("a", "idle");
        assert_eq!(state(&control).as_deref(), Some("idle"));
    }
}
