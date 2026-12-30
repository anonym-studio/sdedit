//! GPUI Kit のエディタの試作（TV2）。日本語入力、1 MiB のファイル、診断の表示を確かめる。
//!
//! 使い方: `cargo run --release -- [ファイル]`。指定がなければ 1 MiB の Rust のコードを作る。
//! ファイルは読むだけで、保存しない。

use std::time::Instant;

use gpui_kit::component::input::{Editor, EditorState, Position};
use gpui_kit::component::highlighter::{Diagnostic, DiagnosticSeverity};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

actions!(spike, [Quit]);

struct View {
    editor: Entity<EditorState>,
    title: SharedString,
}

impl Render for View {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cursor = self.editor.read(cx).cursor_position();
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(div().px_2().py_1().text_sm().child(format!(
                "{}  {}行 {}文字目",
                self.title,
                cursor.line + 1,
                cursor.character + 1
            )))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(Editor::new(&self.editor).h(relative(1.))),
            )
    }
}

/// 約 1 MiB の Rust のコード。先頭に、診断を付ける行と日本語を置く。
fn sample() -> String {
    let mut text = String::from(
        "// 日本語のコメント。ここで入力を試す。\nfn main() {\n    let unused = 1;\n    let total: u32 = \"text\";\n}\n",
    );
    let mut index = 0;
    while text.len() < 1024 * 1024 {
        index += 1;
        text.push_str(&format!(
            "\n/// 関数 {index} の説明。\nfn function_{index}(value: u32) -> u32 {{\n    let label = \"テスト {index}\";\n    value + label.len() as u32\n}}\n"
        ));
    }
    text
}

fn main() {
    let started = Instant::now();
    let path = std::env::args().nth(1);
    let text = match &path {
        Some(path) => match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("{path}: {error}");
                std::process::exit(1);
            }
        },
        None => sample(),
    };
    let title: SharedString = format!(
        "{}（{} KiB）",
        path.as_deref().unwrap_or("sample.rs"),
        text.len() / 1024
    )
    .into();

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
            cx.on_action(|_: &Quit, cx| cx.quit());
            cx.on_window_closed(|cx, _| cx.quit()).detach();
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1000.), px(700.)),
                    cx,
                ))),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, move |window, cx| {
                let editor = cx.new(|cx| {
                    let mut state = EditorState::new(window, cx)
                        .language("rust")
                        .line_number(true)
                        .folding(true)
                        .default_value(text);
                    if let Some(diagnostics) = state.diagnostics_mut() {
                        diagnostics.push(
                            Diagnostic::new(
                                Position::new(2, 8)..Position::new(2, 14),
                                "使われていない変数 `unused`",
                            )
                            .with_severity(DiagnosticSeverity::Warning),
                        );
                        diagnostics.push(
                            Diagnostic::new(
                                Position::new(3, 21)..Position::new(3, 27),
                                "型が違います。`u32` に文字列は代入できません。",
                            )
                            .with_severity(DiagnosticSeverity::Error),
                        );
                    }
                    state
                });
                editor.update(cx, |editor, cx| editor.focus(window, cx));
                eprintln!("window ready: {} ms", started.elapsed().as_millis());
                cx.new(|_| View { editor, title })
            })
            .detach_and_log_err(cx);
        });
}
