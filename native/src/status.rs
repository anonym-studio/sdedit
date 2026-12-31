//! 端末の状態の判定（AG-01、AG-02、AG-15）。今の版の `terminalStatus.ts` と同じ規則。
//! 時刻はミリ秒。

use crate::i18n::tr;
use sdedit_core::pty_manager::Foreground;

/// シェルがこの時間だけ前面にいれば「待機」にする。
const IDLE_DELAY: u64 = 1000;
/// 入力待ちを通知したプログラムが、これより長く動いて終了すれば対話を終えたものとする。
const WAITING_PROGRAM: u64 = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    Running,
    Waiting,
    Completed,
    Error,
}

impl State {
    /// `wsctl` に返す名前。
    pub fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Running => "running",
            Self::Waiting => "waiting",
            Self::Completed => "completed",
            Self::Error => "error",
        }
    }

    /// 次の通知へ移る順。小さいほど先。
    pub fn priority(self) -> u8 {
        match self {
            Self::Waiting => 0,
            Self::Error => 1,
            Self::Running => 2,
            Self::Completed => 3,
            Self::Idle => 4,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => tr("Idle", "待機"),
            Self::Running => tr("Running", "実行中"),
            Self::Waiting => tr("Waiting", "入力待ち"),
            Self::Completed => tr("Completed", "完了"),
            Self::Error => tr("Error", "異常"),
        }
    }
}

pub enum Event {
    /// Enter を送った。
    Input,
    Foreground(Foreground),
    /// 端末の合図か `wsctl notify`。
    Signal(State, String),
    /// `idle_at` の時刻を過ぎたかを確かめる。
    Tick,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Activity {
    pub state: State,
    /// 判定の根拠。
    pub reason: String,
    foreground: Option<Foreground>,
    /// この時刻まで前面がシェルのままなら「待機」にする。
    idle_at: Option<u64>,
    /// 入力待ちを通知した時に前面にいたプログラムと、その時刻。
    waiting_for: Option<(u32, u64)>,
}

impl Activity {
    pub fn new(reason: impl Into<String>) -> Self {
        Self {
            state: State::Running,
            reason: reason.into(),
            foreground: None,
            idle_at: None,
            waiting_for: None,
        }
    }

    /// シェルのプロンプトで鳴ったベル（補完の候補がない場合など）は、合図として扱わない。
    pub fn ignores_bell(&self) -> bool {
        self.foreground.is_some_and(|foreground| foreground.shell)
    }

    fn set(&mut self, state: State, reason: impl Into<String>) {
        self.state = state;
        self.reason = reason.into();
        self.idle_at = None;
        self.waiting_for = None;
    }

    pub fn advance(&mut self, event: Event, now: u64) {
        let shell = self.foreground.is_some_and(|foreground| foreground.shell);
        match event {
            Event::Input => {
                self.set(State::Running, "Input submitted");
                self.idle_at = shell.then_some(now + IDLE_DELAY);
            }
            Event::Signal(state, reason) => {
                let program = self.foreground.filter(|foreground| !foreground.shell);
                self.set(state, reason);
                self.waiting_for = program
                    .filter(|_| state == State::Waiting)
                    .map(|program| (program.group, now));
            }
            Event::Tick => {
                if self.state == State::Running && self.idle_at.is_some_and(|at| now >= at) {
                    self.set(State::Idle, "Shell prompt");
                }
            }
            Event::Foreground(next) => {
                if self.foreground == Some(next) {
                    return;
                }
                self.foreground = Some(next);
                match self.state {
                    State::Running => self.idle_at = next.shell.then_some(now + IDLE_DELAY),
                    State::Idle if !next.shell => self.set(State::Running, "Program running"),
                    State::Waiting => match self.waiting_for {
                        None if !next.shell => self.waiting_for = Some((next.group, now)),
                        None => {}
                        Some((group, _)) if group == next.group => {}
                        Some((_, since)) if next.shell && now - since >= WAITING_PROGRAM => {
                            self.set(State::Idle, "Shell prompt")
                        }
                        Some(_) => self.waiting_for = None,
                    },
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 今の版の `tests/terminalStatus.test.mjs` と同じ場面。
    const SHELL: Foreground = Foreground {
        shell: true,
        group: 100,
    };

    fn program(group: u32) -> Foreground {
        Foreground {
            shell: false,
            group,
        }
    }

    fn run(start: &Activity, events: impl IntoIterator<Item = (Event, u64)>) -> Activity {
        let mut activity = start.clone();
        for (event, now) in events {
            activity.advance(event, now);
        }
        activity
    }

    fn fg(foreground: Foreground, now: u64) -> (Event, u64) {
        (Event::Foreground(foreground), now)
    }

    fn signal(state: State, now: u64) -> (Event, u64) {
        (Event::Signal(state, state.name().into()), now)
    }

    fn started() -> Activity {
        Activity::new("Terminal started")
    }

    fn prompt() -> Activity {
        run(&started(), [fg(SHELL, 0), (Event::Tick, 1000)])
    }

    #[test]
    fn a_shell_at_its_prompt_becomes_idle_after_one_second() {
        let early = run(&started(), [fg(SHELL, 0), (Event::Tick, 999)]);
        assert_eq!(early.state, State::Running);
        assert_eq!(prompt().state, State::Idle);
        let command = run(
            &prompt(),
            [
                (Event::Input, 2000),
                fg(program(200), 2100),
                (Event::Tick, 9000),
            ],
        );
        assert_eq!(command.state, State::Running);
        let ended = run(&command, [fg(SHELL, 12000), (Event::Tick, 13000)]);
        assert_eq!(ended.state, State::Idle);
        let entered = run(&prompt(), [(Event::Input, 2000), (Event::Tick, 2999)]);
        assert_eq!(entered.state, State::Running);
        let empty = run(&prompt(), [(Event::Input, 2000), (Event::Tick, 3000)]);
        assert_eq!(empty.state, State::Idle);
        // 短い合間がある繰り返し処理
        let looping = run(
            &command,
            [
                fg(SHELL, 9100),
                fg(program(201), 9600),
                (Event::Tick, 10200),
            ],
        );
        assert_eq!(looping.state, State::Running);
        let started_without_enter = run(&prompt(), [fg(program(200), 2000)]);
        assert_eq!(started_without_enter.state, State::Running);
    }

    #[test]
    fn waiting_ends_when_the_program_that_asked_for_it_exits_later() {
        let agent = run(
            &prompt(),
            [
                (Event::Input, 2000),
                fg(program(200), 2100),
                signal(State::Waiting, 10000),
            ],
        );
        assert_eq!(agent.state, State::Waiting);
        assert_eq!(run(&agent, [(Event::Input, 11000)]).state, State::Running);
        assert_eq!(run(&agent, [fg(SHELL, 12000)]).state, State::Idle);
        // 通知の直後にコマンドが終了した場合は保つ
        let quick = run(&agent, [fg(SHELL, 11000), (Event::Tick, 60000)]);
        assert_eq!(quick.state, State::Waiting);
        // 合図と前面の切り替わりが逆の順で届いても同じ
        let late = run(
            &prompt(),
            [
                (Event::Input, 2000),
                signal(State::Waiting, 2600),
                fg(program(200), 2700),
                fg(SHELL, 3000),
                (Event::Tick, 60000),
            ],
        );
        assert_eq!(late.state, State::Waiting);
        let after = run(
            &prompt(),
            [
                (Event::Input, 2000),
                fg(program(200), 2100),
                fg(SHELL, 5000),
                signal(State::Waiting, 5100),
                (Event::Tick, 60000),
            ],
        );
        assert_eq!(after.state, State::Waiting);
    }

    #[test]
    fn completed_and_error_survive_the_prompt_until_the_next_enter() {
        for state in [State::Completed, State::Error] {
            let done = run(
                &prompt(),
                [
                    (Event::Input, 2000),
                    fg(program(200), 2100),
                    signal(state, 3000),
                    fg(SHELL, 9000),
                    (Event::Tick, 60000),
                ],
            );
            assert_eq!(done.state, state);
            assert_eq!(run(&done, [(Event::Input, 61000)]).state, State::Running);
        }
    }

    #[test]
    fn only_a_bell_at_the_shell_prompt_is_ignored() {
        assert!(prompt().ignores_bell());
        let busy = run(&prompt(), [(Event::Input, 2000), fg(program(200), 2100)]);
        assert!(!busy.ignores_bell());
        assert!(!started().ignores_bell());
    }
}
