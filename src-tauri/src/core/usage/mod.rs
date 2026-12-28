//! AG-16: エージェントの使用量。各 CLI が出した使用率だけを扱い、推定しない。
//! 値はメモリだけに持つ。GPUI への移行後も使うため、Tauri の型を参照しない

use serde::{Deserialize, Serialize};
use std::{
    ffi::OsString,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Condvar, Mutex, MutexGuard,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

mod antigravity;
mod codex;

const CODEX_INTERVAL: Duration = Duration::from_secs(60);
/// ウィンドウが表示されたかを調べる間隔
const HIDDEN_INTERVAL: Duration = Duration::from_secs(5);
/// 「更新」を続けて押しても、この間は取得し直さない
const REFRESH_LIMIT: Duration = Duration::from_secs(5);
/// 同じ枠のリセット時刻とみなす差（秒）
const SAME_RESET: i64 = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Agent {
    Claude,
    Codex,
    Antigravity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum State {
    Off,
    /// 有効だが、まだ値がない
    Waiting,
    Ok,
    /// ログまたは実行ファイルが見つからない
    NotFound,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Failure {
    SignedOut,
    TimedOut,
    Unreadable,
    Failed,
}

/// 1つの利用枠。時刻はエポック秒
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Window {
    minutes: Option<u32>,
    /// 長さが分からない枠の、CLI が付けた名前
    label: Option<String>,
    used_percent: f64,
    resets_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Group {
    name: Option<String>,
    windows: Vec<Window>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AgentUsage {
    agent: Agent,
    state: State,
    /// CLI が値を出した時刻
    observed_at: Option<i64>,
    groups: Vec<Group>,
    error: Option<Failure>,
}

impl AgentUsage {
    fn new(agent: Agent, state: State) -> Self {
        Self {
            agent,
            state,
            observed_at: None,
            groups: Vec::new(),
            error: None,
        }
    }
}

struct Reading {
    observed_at: i64,
    groups: Vec<Group>,
}

enum Outcome {
    Read(Reading),
    /// 前回から変わっていない
    Unchanged,
    NotFound,
    Failed(Failure),
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub(crate) struct ClaudeSetting {
    enabled: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub(crate) struct CodexSetting {
    enabled: bool,
    /// 空なら `CODEX_HOME`、なければ `~/.codex`
    path: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub(crate) struct AntigravitySetting {
    enabled: bool,
    path: String,
    /// 0 は「更新」を押した時だけ
    minutes: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub(crate) struct Settings {
    claude: ClaudeSetting,
    codex: CodexSetting,
    antigravity: AntigravitySetting,
}

/// アプリの状態を知るための関数。ロックを持たずに呼び出す
pub(crate) struct Host {
    pub(crate) home: Option<PathBuf>,
    pub(crate) codex_home: Option<PathBuf>,
    pub(crate) search_path: fn() -> Option<OsString>,
    /// 開いているフォルダー。この中の実行ファイルは使わない
    pub(crate) roots: Box<dyn Fn() -> Vec<PathBuf> + Send + Sync>,
    /// 表示中のウィンドウがあるか
    pub(crate) visible: Box<dyn Fn() -> bool + Send + Sync>,
    pub(crate) changed: Box<dyn Fn(Vec<AgentUsage>) + Send + Sync>,
}

struct Worker {
    cancel: Arc<AtomicBool>,
    requested: bool,
    finished: Option<Instant>,
}

struct Inner {
    settings: Settings,
    values: [AgentUsage; 3],
    workers: [Option<Worker>; 3],
    running: usize,
}

struct Shared {
    host: Host,
    inner: Mutex<Inner>,
    wake: Condvar,
}

pub(crate) struct Usage(Arc<Shared>);

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn wait<'a>(&self, inner: MutexGuard<'a, Inner>, time: Duration) -> MutexGuard<'a, Inner> {
        self.wake
            .wait_timeout(inner, time)
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .0
    }

    fn publish(&self) {
        let values = self.lock().values.to_vec();
        (self.host.changed)(values);
    }
}

impl Usage {
    pub(crate) fn new(host: Host) -> Self {
        Self(Arc::new(Shared {
            host,
            inner: Mutex::new(Inner {
                settings: Settings::default(),
                values: [Agent::Claude, Agent::Codex, Agent::Antigravity]
                    .map(|agent| AgentUsage::new(agent, State::Off)),
                workers: [None, None, None],
                running: 0,
            }),
            wake: Condvar::new(),
        }))
    }

    /// 設定が変わったエージェントだけをやり直す。複数のウィンドウが同じ設定を渡しても、重複して実行しない
    pub(crate) fn configure(&self, settings: Settings) {
        let mut inner = self.0.lock();
        let changes = [
            (
                Agent::Claude,
                inner.settings.claude != settings.claude,
                settings.claude.enabled,
            ),
            (
                Agent::Codex,
                inner.settings.codex != settings.codex,
                settings.codex.enabled,
            ),
            (
                Agent::Antigravity,
                inner.settings.antigravity != settings.antigravity,
                settings.antigravity.enabled,
            ),
        ];
        if !changes.iter().any(|(_, changed, _)| *changed) {
            return;
        }
        inner.settings = settings.clone();
        for (agent, changed, enabled) in changes {
            if !changed {
                continue;
            }
            let index = agent as usize;
            if let Some(worker) = inner.workers[index].take() {
                worker.cancel.store(true, Ordering::Relaxed);
            }
            let state = if enabled { State::Waiting } else { State::Off };
            inner.values[index] = AgentUsage::new(agent, state);
            if !enabled || agent == Agent::Claude {
                continue;
            }
            let cancel = Arc::new(AtomicBool::new(false));
            let (shared, settings, stop) = (self.0.clone(), settings.clone(), cancel.clone());
            let started = thread::Builder::new()
                .name("sdedit-usage".into())
                .spawn(move || {
                    work(&shared, agent, &settings, &stop);
                    shared.lock().running -= 1;
                    shared.wake.notify_all();
                });
            if started.is_ok() {
                inner.running += 1;
                inner.workers[index] = Some(Worker {
                    cancel,
                    requested: false,
                    finished: None,
                });
            } else {
                inner.values[index].state = State::Failed;
                inner.values[index].error = Some(Failure::Failed);
            }
        }
        drop(inner);
        self.0.wake.notify_all();
        self.0.publish();
    }

    pub(crate) fn snapshot(&self) -> Vec<AgentUsage> {
        self.0.lock().values.to_vec()
    }

    pub(crate) fn refresh(&self) {
        for worker in self.0.lock().workers.iter_mut().flatten() {
            if worker
                .finished
                .is_none_or(|finished| finished.elapsed() >= REFRESH_LIMIT)
            {
                worker.requested = true;
            }
        }
        self.0.wake.notify_all();
    }

    /// `wsctl statusline claude` から受け取った（使用率、リセット時刻）。無効の場合は捨てる
    pub(crate) fn report_claude(
        &self,
        five_hour: Option<(f64, Option<i64>)>,
        seven_day: Option<(f64, Option<i64>)>,
    ) {
        let received: Vec<Window> = [(300, five_hour), (10_080, seven_day)]
            .into_iter()
            .filter_map(|(minutes, value)| {
                let (used, resets_at) = value?;
                window(Some(minutes), None, used, resets_at)
            })
            .collect();
        if received.is_empty() {
            return;
        }
        let mut inner = self.0.lock();
        if !inner.settings.claude.enabled {
            return;
        }
        let value = &mut inner.values[Agent::Claude as usize];
        let previous = value
            .groups
            .pop()
            .map(|group| group.windows)
            .unwrap_or_default();
        value.groups = vec![Group {
            name: None,
            windows: merge(previous, received),
        }];
        value.state = State::Ok;
        value.observed_at = Some(now());
        drop(inner);
        self.0.publish();
    }

    /// 実行中の `agy` を終了させてから戻る
    pub(crate) fn shutdown(&self) {
        let mut inner = self.0.lock();
        for worker in inner.workers.iter_mut().filter_map(Option::take) {
            worker.cancel.store(true, Ordering::Relaxed);
        }
        self.0.wake.notify_all();
        let deadline = Instant::now() + Duration::from_secs(1);
        while inner.running > 0 {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            inner = self.0.wait(inner, left);
        }
    }
}

/// 複数の Claude Code のうち、応答していないものが古い値を送っても戻さない。
/// 同じ枠の使用率は減らないため、高い値を残す
fn merge(previous: Vec<Window>, received: Vec<Window>) -> Vec<Window> {
    let mut merged = previous;
    for window in received {
        let Some(old) = merged.iter_mut().find(|old| old.minutes == window.minutes) else {
            merged.push(window);
            continue;
        };
        let keep = match (old.resets_at, window.resets_at) {
            (Some(old_reset), Some(reset)) => {
                old_reset > reset + SAME_RESET
                    || ((old_reset - reset).abs() <= SAME_RESET
                        && old.used_percent > window.used_percent)
            }
            _ => false,
        };
        if !keep {
            *old = window;
        }
    }
    merged.sort_by_key(|window| window.minutes);
    merged
}

fn window(
    minutes: Option<u32>,
    label: Option<String>,
    used_percent: f64,
    resets_at: Option<i64>,
) -> Option<Window> {
    (used_percent.is_finite() && used_percent >= 0.0).then_some(Window {
        minutes,
        label,
        used_percent,
        resets_at: resets_at.filter(|time| *time > 0),
    })
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs() as i64)
}

/// `2026-12-29T01:02:03.456Z` の形だけを読む
fn parse_utc(text: &str) -> Option<i64> {
    let text = text.strip_suffix('Z')?;
    let (date, time) = text.split_once('T')?;
    let numbers = |text: &str, separator: char| -> Option<[i64; 3]> {
        let mut parts = text.split(separator).map(|part| part.parse().ok());
        let result = [parts.next()??, parts.next()??, parts.next()??];
        parts.next().is_none().then_some(result)
    };
    let [year, month, day] = numbers(date, '-')?;
    let [hour, minute, second] = numbers(time.split('.').next()?, ':')?;
    let in_range = (1970..=9999).contains(&year)
        && (1..=12).contains(&month)
        && (1..=31).contains(&day)
        && (0..24).contains(&hour)
        && (0..60).contains(&minute)
        && (0..=60).contains(&second);
    if !in_range {
        return None;
    }
    // 3月を年の始まりとして数えると、うるう日が年の終わりに来る
    let (year, month) = if month > 2 {
        (year, month - 3)
    } else {
        (year - 1, month + 9)
    };
    let days =
        year * 365 + year / 4 - year / 100 + year / 400 + (month * 153 + 2) / 5 + day - 1 - 719_468;
    Some(days * 86_400 + hour * 3600 + minute * 60 + second)
}

fn work(shared: &Shared, agent: Agent, settings: &Settings, cancel: &AtomicBool) {
    let index = agent as usize;
    let interval = match agent {
        Agent::Antigravity => (settings.antigravity.minutes > 0)
            .then(|| Duration::from_secs(u64::from(settings.antigravity.minutes) * 60)),
        _ => Some(CODEX_INTERVAL),
    };
    let mut next = interval.map(|_| Instant::now());
    let mut codex = codex::Reader::default();
    loop {
        let requested = {
            let mut inner = shared.lock();
            loop {
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                let requested = inner.workers[index]
                    .as_mut()
                    .is_some_and(|worker| std::mem::take(&mut worker.requested));
                if requested {
                    break true;
                }
                let left = next.map(|next| next.saturating_duration_since(Instant::now()));
                if left.is_some_and(|left| left.is_zero()) {
                    break false;
                }
                inner = shared.wait(inner, left.unwrap_or(Duration::from_secs(3600)));
            }
        };
        if !requested && !(shared.host.visible)() {
            next = Some(Instant::now() + HIDDEN_INTERVAL);
            continue;
        }
        let outcome = match agent {
            Agent::Antigravity => {
                antigravity::read(&settings.antigravity.path, &shared.host, cancel)
            }
            _ => codex.read(&settings.codex.path, &shared.host),
        };
        next = interval.map(|interval| Instant::now() + interval);
        let mut inner = shared.lock();
        // 取得の間に設定が変わった場合は、捨てる
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        if let Some(worker) = &mut inner.workers[index] {
            worker.finished = Some(Instant::now());
            worker.requested = false;
        }
        let value = &mut inner.values[index];
        let before = value.clone();
        apply(value, outcome);
        let changed = *value != before;
        drop(inner);
        if changed {
            shared.publish();
        }
    }
}

/// 失敗した場合は、前の値を時刻とともに残す
fn apply(value: &mut AgentUsage, outcome: Outcome) {
    match outcome {
        Outcome::Read(reading) => {
            if value
                .observed_at
                .is_none_or(|old| old <= reading.observed_at)
            {
                value.observed_at = Some(reading.observed_at);
                value.groups = reading.groups;
            }
            value.state = State::Ok;
            value.error = None;
        }
        Outcome::Unchanged => {}
        Outcome::NotFound => {
            value.state = State::NotFound;
            value.error = None;
        }
        Outcome::Failed(error) => {
            value.state = State::Failed;
            value.error = Some(error);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    pub(super) fn host(home: Option<PathBuf>) -> Host {
        Host {
            home,
            codex_home: None,
            search_path: || None,
            roots: Box::new(Vec::new),
            visible: Box::new(|| true),
            changed: Box::new(|_| {}),
        }
    }

    fn claude() -> Settings {
        Settings {
            claude: ClaudeSetting { enabled: true },
            ..Settings::default()
        }
    }

    fn percents(usage: &Usage) -> Vec<f64> {
        usage.snapshot()[0]
            .groups
            .iter()
            .flat_map(|group| group.windows.iter().map(|window| window.used_percent))
            .collect()
    }

    pub(super) fn wait_until(check: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !check() {
            assert!(Instant::now() < deadline, "timed out");
            thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn us0_nothing_runs_while_every_agent_is_off() {
        let visible = Arc::new(AtomicUsize::new(0));
        let count = visible.clone();
        let usage = Usage::new(Host {
            visible: Box::new(move || {
                count.fetch_add(1, Ordering::Relaxed);
                true
            }),
            ..host(None)
        });
        usage.configure(Settings::default());
        usage.refresh();
        usage.report_claude(Some((10.0, None)), None);
        assert!(usage
            .snapshot()
            .iter()
            .all(|value| value.state == State::Off && value.groups.is_empty()));
        assert_eq!(usage.0.lock().running, 0);
        assert_eq!(visible.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn us1_an_idle_session_does_not_bring_back_an_older_value() {
        let usage = Usage::new(host(None));
        usage.configure(claude());
        usage.report_claude(Some((40.0, Some(10_000))), Some((5.0, Some(90_000))));
        assert_eq!(percents(&usage), [40.0, 5.0]);
        // 同じ枠の低い値と、前の枠の値は使わない
        usage.report_claude(Some((30.0, Some(10_030))), None);
        usage.report_claude(Some((99.0, Some(2_000))), None);
        assert_eq!(percents(&usage), [40.0, 5.0]);
        // 次の枠は、低くても使う
        usage.report_claude(Some((1.0, Some(28_000))), None);
        assert_eq!(percents(&usage), [1.0, 5.0]);
        // 数値でない値と負の値は除く
        usage.report_claude(Some((f64::NAN, None)), Some((-1.0, None)));
        assert_eq!(percents(&usage), [1.0, 5.0]);
        usage.configure(Settings::default());
        assert!(percents(&usage).is_empty());
    }

    #[test]
    fn us0_changing_one_agent_keeps_the_others() {
        let home = tempfile::tempdir().unwrap();
        let usage = Usage::new(host(Some(home.path().into())));
        usage.configure(claude());
        usage.report_claude(Some((40.0, None)), None);
        usage.configure(Settings {
            codex: CodexSetting {
                enabled: true,
                path: String::new(),
            },
            ..claude()
        });
        assert_eq!(percents(&usage), [40.0]);
        wait_until(|| usage.snapshot()[1].state == State::NotFound);
        usage.shutdown();
        assert_eq!(usage.0.lock().running, 0);
    }

    #[test]
    fn us0_a_failure_keeps_the_last_value_and_an_old_reading_is_ignored() {
        let reading = |observed_at, used| {
            Outcome::Read(Reading {
                observed_at,
                groups: vec![Group {
                    name: None,
                    windows: window(Some(300), None, used, None).into_iter().collect(),
                }],
            })
        };
        let mut value = AgentUsage::new(Agent::Codex, State::Waiting);
        apply(&mut value, reading(100, 20.0));
        apply(&mut value, reading(50, 10.0));
        apply(&mut value, Outcome::Failed(Failure::Unreadable));
        assert_eq!(value.state, State::Failed);
        assert_eq!(value.observed_at, Some(100));
        assert_eq!(value.groups[0].windows[0].used_percent, 20.0);
    }

    #[test]
    fn us2_reads_utc_times() {
        assert_eq!(parse_utc("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_utc("2000-02-29T12:00:00.123Z"), Some(951_825_600));
        assert_eq!(parse_utc("2026-12-29T00:00:00.000Z"), Some(1_798_502_400));
        for bad in [
            "",
            "2026-12-29",
            "2026-13-01T00:00:00Z",
            "2026-12-29T00:00:00+09:00",
        ] {
            assert_eq!(parse_utc(bad), None, "{bad}");
        }
    }
}
