//! ウィンドウの枠（タイトルバー、ツールバー、サイドバーの見出し、ステータスバー）。
//! 寸法と並びは、今の版の `style.css` と `Workspace.tsx` に合わせる。

use super::tools;
use super::*;
use crate::i18n::tr;

use gpui::{Action, Image, ImageFormat, MouseButton, SharedString};
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    button::{Button, ButtonVariants as _},
    menu::{DropdownMenu as _, PopupMenuItem},
    Icon, Sizable as _, TitleBar,
};

use crate::theme;
use gpui_kit::component::dock::ToggleZoom;

pub(super) const TITLE_HEIGHT: f32 = 38.;

/// アプリの印。
pub(crate) fn app_mark() -> Arc<Image> {
    static MARK: std::sync::OnceLock<Arc<Image>> = std::sync::OnceLock::new();
    MARK.get_or_init(|| {
        let bytes = include_bytes!("../../../src-tauri/icons/128x128.png");
        Arc::new(Image::from_bytes(ImageFormat::Png, bytes.to_vec()))
    })
    .clone()
}

/// 押してもウィンドウの移動を始めず、端末やエディタのフォーカスも奪わない入れ物。
fn controls() -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap_1()
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
}

/// アイコンと、必要なら文字のあるボタン。押すと `action` を送る。
fn tool(
    id: &'static str,
    icon: IconName,
    label: &'static str,
    pressed: bool,
    action: impl Action,
) -> gpui::Stateful<gpui::Div> {
    let color = if pressed {
        theme::accent()
    } else {
        theme::text()
    };
    div()
        .id(id)
        .debug_selector(|| id.into())
        .h(px(26.))
        .min_w(px(26.))
        .px(px(6.))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(5.))
        .rounded(px(5.))
        .text_color(rgb(color))
        .when(pressed, |tool| tool.bg(rgb(theme::accent_bg())))
        .hover(|style| style.bg(rgb(theme::raised())))
        .child(Icon::new(icon).with_size(px(14.)))
        .when(!label.is_empty(), |tool| tool.child(label))
        .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
}

impl Workspace {
    pub(super) fn title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let folder = self
            .folder
            .as_ref()
            .and_then(|folder| folder.file_name())
            .map(|name| name.to_string_lossy().into_owned());
        let identity = div()
            .flex_1()
            .min_w(px(110.))
            .flex()
            .items_center()
            .gap(px(6.))
            // macOS の信号ボタンを避ける。
            .pl(px(4.))
            .child(gpui::img(app_mark()).size(px(20.)).flex_none())
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(folder.clone().unwrap_or_else(|| "sdedit".into())),
            );
        let search = div()
            .id("quick-open-trigger")
            .h(px(26.))
            .w_full()
            .flex()
            .items_center()
            .gap(px(6.))
            .px_2()
            .rounded(px(5.))
            .border_1()
            .border_color(rgb(theme::line()))
            .bg(rgb(theme::canvas()))
            .text_color(rgb(theme::muted()))
            .child(Icon::new(IconName::Search).with_size(px(14.)))
            .child(div().flex_1().child(tr("Quick Open", "クイックオープン")))
            .child(
                div()
                    .px_1()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(rgb(theme::line()))
                    .text_size(px(10.5))
                    .child("⌘P"),
            )
            .on_click(|_, window, cx| window.dispatch_action(Box::new(QuickOpenFile), cx));
        let actions = div()
            .flex_1()
            .min_w(px(110.))
            .flex()
            .justify_end()
            .pr_3()
            .child(controls().child(tool(
                "toggle-sidebar",
                IconName::PanelLeft,
                "",
                self.sidebar,
                ToggleSidebar,
            )));
        let _ = cx;
        TitleBar::new()
            .h(px(TITLE_HEIGHT))
            .bg(rgb(theme::chrome()))
            .border_color(rgb(theme::line()))
            .child(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .text_size(px(12.5))
                    .child(identity)
                    .when(folder.is_some(), |bar| {
                        bar.child(controls().w(px(360.)).min_w(px(180.)).child(search))
                    })
                    .child(actions),
            )
    }

    pub(super) fn toolbar(&self) -> impl IntoElement {
        let divider = || div().w(px(1.)).h(px(14.)).mx(px(2.)).bg(rgb(theme::line()));
        controls()
            .flex_none()
            .h(px(32.))
            .px(px(6.))
            .gap(px(3.))
            .border_b_1()
            .border_color(rgb(theme::line()))
            .bg(rgb(theme::sidebar()))
            .text_size(px(12.))
            .child(tool(
                "new-terminal",
                IconName::SquareTerminal,
                tr("Terminal", "ターミナル"),
                false,
                NewTerminal,
            ))
            .child(tool(
                "search",
                IconName::Search,
                "",
                self.has_tool(tools::SEARCH),
                SearchFolder,
            ))
            .child(tool(
                "git-changes",
                IconName::FileDiff,
                "",
                self.has_tool(tools::GIT),
                ShowGit,
            ))
            .child(tool(
                "terminal-status",
                IconName::ListTree,
                "",
                self.has_tool(tools::TERMINALS),
                ShowTerminals,
            ))
            .child(tool(
                "next-notification",
                IconName::BellRing,
                "",
                false,
                NextNotification,
            ))
            .child(divider())
            .child(
                Button::new("split")
                    .ghost()
                    .small()
                    .icon(IconName::PanelsTopLeft)
                    .label(tr("Split Pane", "ペインを分割"))
                    .dropdown_caret(true)
                    .dropdown_menu(|menu, _, _| {
                        menu.menu(tr("Split Left", "左に分割"), Box::new(SplitLeft))
                            .menu(tr("Split Right", "右に分割"), Box::new(SplitRight))
                            .menu(tr("Split Up", "上に分割"), Box::new(SplitUp))
                            .menu(tr("Split Down", "下に分割"), Box::new(SplitDown))
                    }),
            )
            .child(tool("zoom", IconName::Maximize2, "", false, ToggleZoom))
            .child(div().flex_1())
            .child(tool(
                "agents",
                IconName::Bot,
                "",
                self.has_tool(tools::AGENTS),
                ShowAgents,
            ))
            .child(tool(
                "settings",
                IconName::Settings2,
                "",
                self.has_tool(tools::SETTINGS),
                OpenSettings,
            ))
    }

    pub(super) fn status_bar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let git = self.git.as_ref().map(|git| git.read(cx));
        let branch: Option<SharedString> = git.and_then(|git| {
            if !git.trusted {
                return Some(tr("Git: untrusted", "Git: 未信頼").into());
            }
            let status = git.status.as_ref()?;
            let name = status.branch.clone().or_else(|| status.commit.clone())?;
            Some(name.into())
        });
        let current = self.current(window, cx);
        // 差分や端末にいる間は、エディタの情報を出さない。
        let editor = current
            .and_then(|panel| self.editor(panel))
            .map(|editor| editor.read(cx).summary(cx));
        let tab = current.and_then(|panel| self.editor(panel));
        let settings = crate::settings::get(cx);
        let agent_usage = current
            .and_then(|panel| {
                self.tabs
                    .iter()
                    .find(|tab| PanelId::from(tab.entity_id()) == panel)
            })
            .and_then(|tab| self.usage_line(tab.read(cx), &settings, |setting| setting.status_bar));
        let server = tab
            .as_ref()
            .and_then(|tab| self.language_notice(&tab.read(cx).document.path));
        let item = |text: SharedString| div().child(text);
        div()
            .flex_none()
            .h(px(22.))
            .px_3()
            .flex()
            .items_center()
            .gap_4()
            .border_t_1()
            .border_color(rgb(theme::line()))
            .bg(rgb(theme::chrome()))
            .text_size(px(11.5))
            .text_color(rgb(theme::muted()))
            .when_some(branch, |bar, branch| {
                bar.child(
                    controls().child(
                        div()
                            .id("branch")
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(Icon::new(IconName::GitBranch).with_size(px(12.)))
                            .child(branch)
                            .on_click(|_, window, cx| {
                                window.dispatch_action(Box::new(ShowGit), cx)
                            }),
                    ),
                )
            })
            .when_some(agent_usage, |bar, usage| bar.child(item(usage.into())))
            .child(div().flex_1())
            .when_some(server, |bar, server| {
                bar.child(
                    controls().child(div().id("language-server").child(server).on_click(
                        |_, window, cx| window.dispatch_action(Box::new(ShowProblems), cx),
                    )),
                )
            })
            .when_some(editor, |bar, editor| {
                bar.child(item(
                    format!("Ln {}, Col {}", editor.line, editor.column).into(),
                ))
                .child(item("UTF-8".into()))
                .children(tab.map(|tab| {
                    let (ends, indent, language) = (tab.clone(), tab.clone(), tab);
                    let newline = editor.newline;
                    controls()
                        .gap_3()
                        .child(div().id("indent").child(editor.indent.clone()).on_click(
                            move |_, _, cx| indent.update(cx, |tab, cx| tab.cycle_indent(cx)),
                        ))
                        .child(div().id("line-ends").child(newline).on_click(
                            move |_, window, cx| {
                                ends.update(cx, |tab, cx| tab.toggle_line_ends(window, cx))
                            },
                        ))
                        .child(
                            Button::new("language")
                                .ghost()
                                .xsmall()
                                .label(language_name(editor.language).to_owned())
                                .dropdown_menu(move |mut menu, _, _| {
                                    for id in LANGUAGES {
                                        let tab = language.clone();
                                        menu = menu.item(
                                            PopupMenuItem::new(language_name(id)).on_click(
                                                move |_, _, cx| {
                                                    tab.update(cx, |tab, cx| {
                                                        tab.set_language(id, cx)
                                                    })
                                                },
                                            ),
                                        );
                                    }
                                    menu
                                }),
                        )
                }))
            })
    }
}

/// 選べる色分けの言語。
const LANGUAGES: [&str; 18] = [
    "text",
    "rust",
    "typescript",
    "tsx",
    "javascript",
    "json",
    "python",
    "ruby",
    "bash",
    "markdown",
    "html",
    "css",
    "yaml",
    "toml",
    "make",
    "cmake",
    "sql",
    "powershell",
];

/// 色分けの言語の、表示する名前。
fn language_name(id: &str) -> &str {
    match id {
        "text" => "Plain Text",
        "rust" => "Rust",
        "typescript" => "TypeScript",
        "tsx" => "TSX",
        "javascript" => "JavaScript",
        "json" => "JSON",
        "python" => "Python",
        "ruby" => "Ruby",
        "bash" => "Shell",
        "markdown" => "Markdown",
        "html" => "HTML",
        "css" => "CSS",
        "yaml" => "YAML",
        "toml" => "TOML",
        "make" => "Makefile",
        "cmake" => "CMake",
        "sql" => "SQL",
        "powershell" => "PowerShell",
        other => other,
    }
}
