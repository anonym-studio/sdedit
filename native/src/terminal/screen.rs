//! 端末の状態と、端末のプログラムからの通知。画面の部品に依存しないので、単独でテストできる。

use libghostty_vt::{
    effect::{
        DesktopNotification, OnBell, OnDesktopNotification, OnPtyWrite, OnSemanticPrompt,
        SemanticPrompt,
    },
    error::Result,
    mode::Mode,
    Terminal,
};

#[derive(Default)]
struct Effects {
    /// 端末が問い合わせに返すバイト列。`vt_write` の後に PTY へ書く。
    replies: Vec<u8>,
    signals: Vec<Signal>,
}

/// 端末のプログラムからの合図。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Signal {
    Bell,
    /// OSC 9／777 の通知。
    Notice(String),
    /// OSC 133;D の、コマンドの終了コード。
    Exit(i32),
}

impl OnPtyWrite for Effects {
    fn on_pty_write<'t>(&mut self, _: &'t Terminal<'_>, data: &'t [u8]) {
        self.replies.extend_from_slice(data);
    }
}

impl OnBell for Effects {
    fn on_bell(&mut self, _: &Terminal<'_>) {
        self.signals.push(Signal::Bell);
    }
}

impl OnDesktopNotification for Effects {
    fn on_desktop_notification<'t>(
        &mut self,
        _: &'t Terminal<'_>,
        notification: DesktopNotification<'t>,
    ) {
        let parts = [notification.title(), notification.body()];
        let message: Vec<_> = parts
            .iter()
            .filter(|part| !part.is_empty())
            .map(|part| String::from_utf8_lossy(part).into_owned())
            .collect();
        self.signals.push(Signal::Notice(message.join(" · ")));
    }
}

impl OnSemanticPrompt for Effects {
    fn on_semantic_prompt<'t>(&mut self, _: &'t Terminal<'_>, prompt: SemanticPrompt<'t>) {
        if let Some(code) = prompt.exit_code() {
            self.signals.push(Signal::Exit(code));
        }
    }
}

/// 端末のテーマの、背景、文字、カーソルの色。
fn set_colors(terminal: &mut Terminal<'static>) -> Result<()> {
    let color = |value: u32| {
        let [_, r, g, b] = value.to_be_bytes();
        libghostty_vt::color::Rgb { r, g, b }
    };
    terminal.set_default_bg_color(Some(color(crate::theme::terminal_bg())))?;
    terminal.set_default_fg_color(Some(color(crate::theme::terminal_fg())))?;
    terminal.set_default_cursor_color(Some(color(crate::theme::terminal_cursor())))?;
    Ok(())
}

pub struct Screen {
    pub terminal: Terminal<'static>,
}

impl Screen {
    pub fn new(cols: u16, rows: u16, scrollback: usize) -> Result<Self> {
        let mut terminal = Terminal::new(cols, rows)?;
        terminal.set_scrollback_max_lines(Some(scrollback))?;
        set_colors(&mut terminal)?;
        terminal
            .register_effects(Effects::default())
            .and_then(|effects| effects.with_on_pty_write())
            .and_then(|effects| effects.with_on_bell())
            .and_then(|effects| effects.with_on_desktop_notification())
            .and_then(|effects| effects.with_on_semantic_prompt())?;
        Ok(Self { terminal })
    }

    /// 出力を反映し、PTY に返すバイト列を受け取る。
    /// テーマの変更を反映する。
    pub fn recolor(&mut self) {
        let _ = set_colors(&mut self.terminal);
    }

    pub fn set_scrollback(&mut self, lines: usize) {
        let _ = self.terminal.set_scrollback_max_lines(Some(lines));
    }

    pub fn feed(&mut self, data: &[u8]) -> Vec<u8> {
        self.terminal.vt_write(data);
        self.terminal
            .effect_handler_mut::<Effects>()
            .map(|effects| std::mem::take(&mut effects.replies))
            .unwrap_or_default()
    }

    /// 前に呼んでから届いた合図。
    pub fn signals(&mut self) -> Vec<Signal> {
        self.terminal
            .effect_handler_mut::<Effects>()
            .map(|effects| std::mem::take(&mut effects.signals))
            .unwrap_or_default()
    }

    /// 貼り付けで PTY に送る文字列。
    pub fn bracketed_paste(&self) -> bool {
        self.terminal.mode(Mode::BRACKETED_PASTE).unwrap_or(false)
    }

    pub fn paste(&self, text: &str) -> String {
        if self.bracketed_paste() {
            // ESC を残すと、貼り付けの終わりを偽装して後ろをコマンドにできる。
            format!("\x1b[200~{}\x1b[201~", text.replace('\x1b', ""))
        } else {
            text.replace('\n', "\r")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sdedit_core::pty_manager::{PtyEvent, PtyLaunch, PtyManager};
    use std::{sync::mpsc, time::Duration};

    fn screen() -> Screen {
        Screen::new(40, 5, 100).unwrap()
    }

    #[test]
    fn answers_queries_and_reports_signals() {
        let mut screen = screen();
        assert_eq!(screen.feed(b"\x1b[6n"), b"\x1b[1;1R");
        assert!(screen.feed(b"plain").is_empty());
        screen.feed(b"\x07\x1b]9;done\x07\x1b]133;D;2\x07");
        assert_eq!(
            screen.signals(),
            [Signal::Bell, Signal::Notice("done".into()), Signal::Exit(2)]
        );
        assert!(screen.signals().is_empty());
    }

    #[test]
    fn a_pasted_end_marker_cannot_leave_the_bracketed_paste() {
        let mut screen = screen();
        assert_eq!(screen.paste("a\nb"), "a\rb");
        screen.feed(b"\x1b[?2004h");
        // 1回の置き換えでは、残りがつながって終端の列になる。
        let text = screen.paste("x\x1b[20\x1b[201~1~rm\n");
        assert_eq!(text.matches('\x1b').count(), 2);
        assert!(text.starts_with("\x1b[200~x") && text.ends_with("\x1b[201~"));
    }

    #[cfg(unix)]
    #[test]
    fn output_larger_than_the_queue_arrives_without_loss() {
        let folder = tempfile::tempdir().unwrap();
        let command = sdedit_control::Launch {
            program: "/bin/sh".into(),
            args: vec![
                "-c".into(),
                "i=0; while [ $i -lt 20000 ]; do echo line-$i; i=$((i+1)); done".into(),
            ],
        };
        let pty = PtyManager::default();
        // 表示側が追いつかない場合と同じく、待ち行列を小さくする。
        let (sender, receiver) = mpsc::sync_channel(1);
        pty.create(
            "test".into(),
            folder.path(),
            40,
            5,
            None,
            PtyLaunch::Program(command),
            move |event| sender.send(event).is_ok(),
        )
        .unwrap();
        let mut screen = screen();
        let mut output = Vec::new();
        while let PtyEvent::Output { data } =
            receiver.recv_timeout(Duration::from_secs(30)).unwrap()
        {
            screen.feed(&data);
            output.extend(data);
        }
        let text = String::from_utf8(output).unwrap();
        assert_eq!(text.lines().count(), 20000);
        assert!(text.trim_end().ends_with("line-19999"));
    }
}
