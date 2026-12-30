//! アプリ全体の操作（AP1）。コマンドパレット、About、`sdedit` コマンドの導入、ドロップで開く。

use gpui::{ClipboardItem, ExternalPaths};
use sdedit_core::{command_installer, error_log, open_request};

use super::*;
use crate::commands::COMMANDS;
use crate::migrate;
use crate::palette::{self, Palette, PaletteEvent};
use crate::shortcuts_view::ShortcutsView;

impl Workspace {
    pub(super) fn show_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let items = palette::command_items(cx);
        let placeholder = tr("Command", "コマンド");
        self.open_picker(items, placeholder, window, cx, |_, index, window, cx| {
            window.dispatch_action((COMMANDS[index].action)(), cx);
        });
    }

    /// タブグループを名前で選ぶ。
    pub(super) fn pick_group(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let items = self
            .sets
            .iter()
            .enumerate()
            .map(|(index, group)| palette::Item {
                index,
                name: group.name.clone(),
                keys: if index < 9 {
                    format!("cmd-{}", index + 1)
                } else {
                    String::new()
                },
                search: group.name.clone(),
            })
            .collect();
        let placeholder = tr("Tab group", "タブグループ");
        self.open_picker(
            items,
            placeholder,
            window,
            cx,
            |workspace, index, window, cx| {
                workspace.select_group(index, window, cx);
            },
        );
    }

    pub(super) fn pick_symbol(
        &mut self,
        found: anyhow::Result<Vec<(String, lsp_types::Position)>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let found = found.unwrap_or_default();
        let items = found
            .iter()
            .enumerate()
            .map(|(index, (name, position))| palette::Item {
                index,
                name: name.clone(),
                keys: (position.line + 1).to_string(),
                search: name.clone(),
            })
            .collect();
        self.symbols = found.into_iter().map(|(_, position)| position).collect();
        let placeholder = tr("Symbol", "シンボル");
        self.open_picker(
            items,
            placeholder,
            window,
            cx,
            |workspace, index, window, cx| {
                let editor = workspace.current_editor(window, cx);
                if let (Some(editor), Some(position)) =
                    (editor, workspace.symbols.get(index).copied())
                {
                    let state = editor.read(cx).state.clone();
                    state.update(cx, |state, cx| {
                        state.set_cursor_position(position, window, cx)
                    });
                }
            },
        );
    }

    fn open_picker(
        &mut self,
        items: Vec<palette::Item>,
        placeholder: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
        run: fn(&mut Self, usize, &mut Window, &mut Context<Self>),
    ) {
        if self.palette.is_some() {
            return;
        }
        let previous = window.focused(cx);
        let panel = cx.new(|cx| Palette::new(items, placeholder, window, cx));
        cx.subscribe_in(&panel, window, move |workspace, _, event, window, cx| {
            let Some((_, previous)) = workspace.palette.take() else {
                return;
            };
            if let Some(previous) = previous {
                window.focus(&previous, cx);
            }
            // 開く前の場所に対して実行する。
            if let PaletteEvent::Run(index) = event {
                run(workspace, *index, window, cx);
            }
            cx.notify();
        })
        .detach();
        self.palette = Some((panel, previous));
        cx.notify();
    }

    pub(super) fn show_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = self
            .shortcuts_view
            .get_or_insert_with(|| cx.new(ShortcutsView::new))
            .clone();
        self.open_tool(tools::SHORTCUTS, view, window, cx);
    }

    pub(super) fn show_about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let log = self
            .store
            .as_ref()
            .map(|store| error_log::log_file_path(store.dir()).display().to_string());
        let detail = format!(
            "{} {}\nmacOS ({})\n{}\nMIT License",
            tr("Version", "版"),
            env!("CARGO_PKG_VERSION"),
            std::env::consts::ARCH,
            log.as_deref().unwrap_or_default(),
        );
        // 依存の一覧は、`.app` の中にだけある。
        let licenses = std::env::current_exe()
            .ok()
            .and_then(|exe| Some(exe.parent()?.parent()?.join("Resources")))
            .map(|resources| resources.join("THIRD_PARTY_LICENSES.txt"))
            .filter(|file| file.is_file());
        let mut buttons = vec![
            tr("Close", "閉じる"),
            tr("Copy", "コピー"),
            tr("Project Page", "プロジェクトのページ"),
        ];
        if licenses.is_some() {
            buttons.push(tr("Licenses", "ライセンス"));
        }
        let answer = window.prompt(PromptLevel::Info, "sdedit", Some(&detail), &buttons, cx);
        cx.spawn_in(window, async move |workspace, cx| match answer.await {
            Ok(1) => {
                let _ = cx.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string(detail)));
            }
            Ok(2) => {
                let _ = cx.update(|_, cx| cx.open_url("https://github.com/anonym-studio/sdedit"));
            }
            Ok(3) => {
                if let Some(file) = licenses {
                    let _ = workspace.update_in(cx, |workspace, window, cx| {
                        workspace.open_path(&file, None, window, cx)
                    });
                }
            }
            _ => {}
        })
        .detach();
    }

    /// 端末から `sdedit` で開くための起動用のファイルを、導入・削除する。
    pub(super) fn install_command(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = tr("sdedit command", "sdedit コマンド");
        let found = std::env::var_os("HOME")
            .zip(std::env::current_exe().ok())
            .ok_or_else(|| "No home folder.".to_owned())
            .and_then(|(home, program)| {
                // 起動用のファイルは、`sdedit` という名前の実行ファイルだけを扱う。
                if program.file_name().is_none_or(|name| name != "sdedit") {
                    return Err(tr(
                        "Available in the packaged app.",
                        "配布版のアプリで使えます。",
                    )
                    .to_owned());
                }
                command_installer::info(Path::new(&home), &program)
            });
        let info = match found {
            Ok(info) => info,
            Err(error) => {
                editing::report(title, &error, window, cx);
                return;
            }
        };
        // 利用者の場所と、全体の場所。書き込む権限がなければ、内容を示すエラーになる。
        let content = info.content;
        let choices: Vec<_> = info
            .targets
            .into_iter()
            .map(|target| {
                let installed = matches!(target.state, "installed" | "outdated");
                let folder = match target.id {
                    "system" => "/usr/local/bin",
                    _ => "~/.local/bin",
                };
                let label = match installed {
                    true => trf!("Remove from {folder}", "{folder} から削除"),
                    false => trf!("Install to {folder}", "{folder} へ導入"),
                };
                (label, target.path, installed)
            })
            .collect();
        let mut buttons: Vec<&str> = choices.iter().map(|(label, ..)| label.as_str()).collect();
        buttons.push(tr("Cancel", "キャンセル"));
        let answer = window.prompt(PromptLevel::Info, title, Some(&content), &buttons, cx);
        cx.spawn_in(window, async move |workspace, cx| {
            let Some((_, path, installed)) = answer.await.ok().and_then(|at| choices.get(at))
            else {
                return;
            };
            let done = match installed {
                true => command_installer::uninstall(path, &content),
                false => command_installer::install(path, &content),
            };
            if let Err(error) = done {
                let detail = format!("{}\n{error}", path.display());
                let _ = workspace.update_in(cx, |_, window, cx| {
                    editing::report(title, &detail, window, cx)
                });
            }
        })
        .detach();
    }

    /// 今の版の書き出しを読み込む。今の版の内容は変えない。
    pub(super) fn import_data(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = tr("Import from sdedit 0.1", "今の版からの引き継ぎ");
        let (Some(source), Some(dest)) = (migrate::source_dir(), crate::settings::dir(cx)) else {
            return;
        };
        if !source.join(migrate::EXPORT).is_file() {
            let detail = tr(
                "Run \"Export Data for the Next Version\" in the current version first.",
                "先に、今の版で「次の版への引き継ぎデータを書き出す」を実行してください。",
            );
            editing::report(title, detail, window, cx);
            return;
        }
        let answer = window.prompt(
            PromptLevel::Info,
            title,
            Some(tr(
                "Settings and shortcuts are replaced. Recent folders, layouts of folders not yet opened here, unsaved changes, comments and permissions are added. The current version's data is not changed.",
                "設定とキー割り当ては置き換えます。最近のフォルダー、このアプリで開いていないフォルダーの配置、未保存の内容、コメント、許可の記録は追加します。今の版の内容は変えません。",
            )),
            &[tr("Import", "引き継ぐ"), tr("Cancel", "キャンセル")],
            cx,
        );
        cx.spawn_in(window, async move |workspace, cx| {
            if answer.await != Ok(0) {
                return;
            }
            let _ = workspace.update_in(cx, |_, window, cx| {
                match migrate::import(&source, &dest) {
                    Ok(imported) => {
                        if let Some(settings) = imported.settings {
                            crate::settings::update(cx, |current| *current = settings);
                        }
                        let pane = crate::settings::get(cx).terminal_pane_shortcuts;
                        let mut skipped = imported.skipped;
                        if let Some(shortcuts) = imported.shortcuts {
                            if let Err(error) = crate::commands::set(shortcuts, pane, cx) {
                                skipped.push(error);
                            }
                        }
                        let mut detail = trf!(
                            "Recent folders: {}\nUnsaved files: {}\nComments: {}\nPermissions: {}\nLayouts: {}",
                            "最近のフォルダー: {}\n未保存のファイル: {}\nコメント: {}\n許可の記録: {}\n配置: {}",
                            imported.recent,
                            imported.drafts,
                            imported.comments,
                            imported.trusted,
                            imported.layouts
                        );
                        if !skipped.is_empty() {
                            detail.push_str(&format!(
                                "\n\n{}\n{}",
                                tr("Not imported:", "引き継げなかったもの:"),
                                skipped.join("\n")
                            ));
                        }
                        drop(window.prompt(
                            PromptLevel::Info,
                            title,
                            Some(&detail),
                            &[tr("Close", "閉じる")],
                            cx,
                        ));
                    }
                    Err(error) => editing::report(title, &error, window, cx),
                }
            });
        })
        .detach();
    }

    /// ウィンドウに落としたフォルダーやファイルを開く。
    pub(super) fn open_dropped(&mut self, paths: &ExternalPaths, cx: &mut Context<Self>) {
        let request = open_request::from_dropped(paths.paths().to_vec());
        if !request.is_empty() && crate::app::manages_windows(cx) {
            cx.defer(|cx| crate::app::open_request(request, cx));
        }
    }
}
