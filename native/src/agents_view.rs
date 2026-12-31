//! 「エージェント連携」のタブ。使用量の表示、フックの設定例、同梱スキルの導入。

use std::path::PathBuf;

use gpui::prelude::*;
use gpui::{
    div, px, rgb, App, ClipboardItem, Context, EventEmitter, FocusHandle, Focusable, PromptLevel,
    SharedString, Window,
};
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent};
use sdedit_core::agent_skills::{self, SkillInstallState};

use crate::i18n::{english, tr};
use crate::settings::{self, AgentSetting, Settings};
use crate::{theme, trf, usage};

/// 今の版の設定例（`agentHooks.ts`）。どのエージェントでも動作は未確認。
const HOOKS: [(&str, &str, &str); 3] = [
    (
        "Claude Code",
        ".claude/settings.local.json",
        r#"{
  "hooks": {
    "Notification": [
      { "matcher": "", "hooks": [{ "type": "command", "command": "wsctl hook claude waiting" }] }
    ],
    "Stop": [
      { "matcher": "", "hooks": [{ "type": "command", "command": "wsctl hook claude completed" }] }
    ]
  }
}"#,
    ),
    (
        "Gemini CLI",
        ".gemini/settings.json",
        r#"{
  "hooks": {
    "Notification": [
      { "hooks": [{ "type": "command", "command": "wsctl hook gemini waiting" }] }
    ],
    "AfterAgent": [
      { "hooks": [{ "type": "command", "command": "wsctl hook gemini completed" }] }
    ]
  }
}"#,
    ),
    (
        "Codex CLI",
        "~/.codex/config.toml",
        r#"notify = ["wsctl", "hook", "codex", "completed"]"#,
    ),
];

/// `settings` に、`template` のフックを足す。ほかの設定と、既にあるフックは残す。
/// 戻り値は、まとめた内容と、足したフックの数。
fn with_hooks(settings: &str, template: &str) -> Result<(String, usize), String> {
    let invalid = || {
        tr(
            "The copied text is not the agent's settings.",
            "コピーした内容は、エージェントの設定ではありません。",
        )
        .to_owned()
    };
    let mut merged: serde_json::Value = match settings.trim() {
        "" => serde_json::json!({}),
        text => serde_json::from_str(text).map_err(|_| invalid())?,
    };
    let template: serde_json::Value = serde_json::from_str(template).map_err(|_| invalid())?;
    let hooks = merged
        .as_object_mut()
        .ok_or_else(invalid)?
        .entry("hooks")
        .or_insert_with(|| serde_json::json!({}))
        .as_object_mut()
        .ok_or_else(invalid)?;
    let mut added = 0;
    for (event, entries) in template["hooks"].as_object().ok_or_else(invalid)? {
        let present = hooks
            .entry(event.clone())
            .or_insert_with(|| serde_json::json!([]))
            .as_array_mut()
            .ok_or_else(invalid)?;
        for entry in entries.as_array().into_iter().flatten() {
            if !present.contains(entry) {
                present.push(entry.clone());
                added += 1;
            }
        }
    }
    let text = serde_json::to_string_pretty(&merged).map_err(|error| error.to_string())?;
    Ok((text, added))
}

/// 変わった行。並びと字下げをそろえてから比べる。
fn changes(before: &str, after: &str) -> Vec<String> {
    let tidy = |text: &str| {
        let value = serde_json::from_str::<serde_json::Value>(text).ok();
        value
            .and_then(|value| serde_json::to_string_pretty(&value).ok())
            .map(|text| text + "\n")
            .unwrap_or_default()
    };
    let (before, after) = (tidy(before), tidy(after));
    similar::TextDiff::from_lines(&before, &after)
        .iter_all_changes()
        .filter_map(|change| {
            let mark = match change.tag() {
                similar::ChangeTag::Insert => '+',
                similar::ChangeTag::Delete => '-',
                similar::ChangeTag::Equal => return None,
            };
            Some(format!("{mark} {}", change.value().trim_end()))
        })
        .collect()
}

type Agent = fn(&mut Settings) -> &mut AgentSetting;

pub struct AgentsView {
    root: PathBuf,
    home: Option<PathBuf>,
    /// 使用量の今の値。ウィンドウが更新する。
    snapshot: serde_json::Value,
    pub message: String,
    /// 直前にまとめた設定で、変わった行。
    changed: Vec<String>,
    focus: FocusHandle,
}

pub enum AgentsEvent {
    Refresh,
}

impl EventEmitter<PanelEvent> for AgentsView {}
impl EventEmitter<AgentsEvent> for AgentsView {}

impl AgentsView {
    pub fn new(root: PathBuf, home: Option<PathBuf>, cx: &mut Context<Self>) -> Self {
        Self {
            root,
            home,
            snapshot: serde_json::Value::Null,
            message: String::new(),
            changed: Vec::new(),
            focus: cx.focus_handle(),
        }
    }

    pub fn show(&mut self, snapshot: serde_json::Value, cx: &mut Context<Self>) {
        if self.snapshot != snapshot {
            self.snapshot = snapshot;
            cx.notify();
        }
    }

    /// クリップボードの Claude Code の設定に、`statusLine` を加えて書き戻す。
    fn merge_status_line(&mut self, cx: &mut Context<Self>) {
        let existing = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default();
        match usage::with_status_line(&existing) {
            Ok(merged) => {
                self.changed = changes(&existing, &merged);
                cx.write_to_clipboard(ClipboardItem::new_string(merged));
                self.message = tr(
                    "Copied the merged settings. Save them to ~/.claude/settings.json.",
                    "まとめた設定をコピーしました。~/.claude/settings.json に保存してください。",
                )
                .into();
            }
            Err(error) => self.message = error,
        }
        cx.notify();
    }

    /// クリップボードの設定にフックを加えて、書き戻す。
    fn merge_hooks(&mut self, template: &str, target: &str, cx: &mut Context<Self>) {
        let existing = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default();
        match with_hooks(&existing, template) {
            Ok((_, 0)) => {
                self.message = tr("The hooks are already there.", "フックは追加済みです。").into();
            }
            Ok((merged, added)) => {
                self.changed = changes(&existing, &merged);
                cx.write_to_clipboard(ClipboardItem::new_string(merged));
                self.message = trf!(
                    "Added {added} hooks and copied. Save it to {target}.",
                    "フックを{added}件加えてコピーしました。{target} に保存してください。"
                );
            }
            Err(error) => self.message = error,
        }
        cx.notify();
    }

    /// 変更されたファイルは、確認してから上書きする。
    pub fn install(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let modified = agent_skills::target_status(id, Some(&self.root), self.home.as_deref())
            .is_ok_and(|info| info.state == SkillInstallState::Modified);
        if !modified {
            self.write_skill(id, false, cx);
            return;
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            tr(
                "The skill file was changed. Overwrite it?",
                "スキルのファイルが変更されています。上書きしますか？",
            ),
            None,
            &[tr("Overwrite", "上書きする"), tr("Cancel", "キャンセル")],
            cx,
        );
        cx.spawn(async move |view, cx| {
            if answer.await == Ok(0) {
                let _ = view.update(cx, |view, cx| view.write_skill(id, true, cx));
            }
        })
        .detach();
    }

    fn write_skill(&mut self, id: &str, overwrite: bool, cx: &mut Context<Self>) {
        self.message =
            match agent_skills::install(id, Some(&self.root), self.home.as_deref(), overwrite) {
                Ok(info) => trf!(
                    "Installed {}",
                    "{} に導入しました",
                    info.target_path.display()
                ),
                Err(error) => error,
            };
        cx.notify();
    }

    fn button(id: impl Into<SharedString>, label: &str, on: bool) -> gpui::Stateful<gpui::Div> {
        let id: SharedString = id.into();
        div()
            .id(id)
            .px_2()
            .flex_none()
            .rounded(px(5.))
            .border_1()
            .border_color(rgb(theme::line()))
            .when(on, |button| {
                button
                    .bg(rgb(theme::accent_bg()))
                    .text_color(rgb(theme::accent()))
            })
            .hover(|style| style.bg(rgb(theme::raised())))
            .child(label.to_owned())
    }

    fn heading(label: &'static str) -> gpui::Div {
        div()
            .pt_3()
            .text_size(px(10.5))
            .font_weight(gpui::FontWeight::BOLD)
            .text_color(rgb(theme::muted()))
            .child(label)
    }

    fn toggle(
        id: String,
        label: &'static str,
        on: bool,
        agent: Agent,
        field: u8,
    ) -> impl IntoElement {
        Self::button(id, label, on).on_click(move |_, window, cx| {
            settings::update(cx, |settings| {
                let setting = agent(settings);
                match field {
                    0 => setting.enabled = !on,
                    1 => setting.status_bar = !on,
                    _ => setting.terminal = !on,
                }
            });
            window.refresh();
        })
    }
}

impl Focusable for AgentsView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for AgentsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut current = settings::get(cx);
        let now = usage::now();
        let agents: [(&str, &str, Agent); 3] = [
            ("claude", "Claude Code", |s| &mut s.usage.claude),
            ("codex", "Codex CLI", |s| &mut s.usage.codex),
            ("antigravity", "Antigravity CLI", |s| {
                &mut s.usage.antigravity
            }),
        ];
        let usage_rows: Vec<_> = agents
            .into_iter()
            .map(|(key, name, agent)| {
                let setting = agent(&mut current).clone();
                let value = usage::line(&self.snapshot, key, now);
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(div().w(px(130.)).flex_none().child(name))
                    .child(Self::toggle(
                        format!("{key}-on"),
                        tr("Collect", "収集する"),
                        setting.enabled,
                        agent,
                        0,
                    ))
                    .child(Self::toggle(
                        format!("{key}-status"),
                        tr("Status bar", "ステータスバー"),
                        setting.status_bar,
                        agent,
                        1,
                    ))
                    .child(Self::toggle(
                        format!("{key}-terminal"),
                        tr("Terminal", "端末"),
                        setting.terminal,
                        agent,
                        2,
                    ))
                    .child(
                        div()
                            .text_color(rgb(theme::muted()))
                            .child(value.unwrap_or_else(|| tr("no value", "値なし").to_owned())),
                    )
            })
            .collect();
        let hooks =
            HOOKS.iter().map(|(name, target, snippet)| {
                div()
                    .flex()
                    .gap_2()
                    .child(div().w(px(130.)).flex_none().child(*name))
                    .child(
                        Self::button(format!("hook-{name}"), tr("Copy", "コピー"), false).on_click(
                            cx.listener(move |view, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string((*snippet).into()));
                                view.message = trf!(
                                    "Copied the settings for {target}",
                                    "{target} 用の設定をコピーしました"
                                );
                                cx.notify();
                            }),
                        ),
                    )
                    .when(snippet.starts_with('{'), |row| {
                        row.child(
                            Self::button(
                                format!("merge-{name}"),
                                tr("Add to copied settings", "コピーした設定に加える"),
                                false,
                            )
                            .on_click(cx.listener(
                                move |view, _, _, cx| view.merge_hooks(snippet, target, cx),
                            )),
                        )
                    })
                    .child(div().text_color(rgb(theme::muted())).child(*target))
            });
        let skills = agent_skills::list_status(Some(&self.root), self.home.as_deref());
        let skills = skills.into_iter().map(|info| {
            let (id, label) = (
                info.id,
                if english() {
                    info.label_en
                } else {
                    info.label_ja
                },
            );
            let state = match info.state {
                SkillInstallState::NotInstalled => tr("not installed", "未導入"),
                SkillInstallState::UpToDate => tr("up to date", "最新"),
                SkillInstallState::Outdated => tr("outdated", "古い版"),
                SkillInstallState::Modified => tr("modified", "変更あり"),
            };
            div()
                .flex()
                .gap_2()
                .child(
                    Self::button(format!("skill-{id}"), tr("Install", "導入"), false).on_click(
                        cx.listener(move |view, _, window, cx| view.install(id, window, cx)),
                    ),
                )
                .child(div().w(px(90.)).flex_none().child(state))
                .child(div().min_w_0().truncate().child(label))
        });
        div()
            .id("agents")
            .track_focus(&self.focus)
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1()
            .p_4()
            .when(!self.message.is_empty(), |view| {
                view.child(
                    div()
                        .text_color(rgb(theme::accent()))
                        .child(self.message.clone()),
                )
            })
            .children(self.changed.iter().map(|line| {
                div()
                    .font_family("Menlo")
                    .text_size(px(11.))
                    .whitespace_nowrap()
                    .bg(rgb(match line.starts_with('+') {
                        true => theme::diff_added(),
                        false => theme::diff_removed(),
                    }))
                    .child(line.clone())
            }))
            .child(Self::heading(tr("USAGE", "使用量")))
            .children(usage_rows)
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Self::button("usage-refresh", tr("Refresh", "更新"), false)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(AgentsEvent::Refresh))),
                    )
                    .child(
                        Self::button(
                            "status-line",
                            tr(
                                "Add statusLine to the copied settings.json",
                                "コピーした settings.json に statusLine を加える",
                            ),
                            false,
                        )
                        .on_click(cx.listener(|view, _, _, cx| view.merge_status_line(cx))),
                    ),
            )
            .child(Self::heading(tr(
                "HOOK SETTINGS (UNVERIFIED)",
                "フックの設定例（動作は未確認）",
            )))
            .children(hooks)
            .child(Self::heading(tr("BUNDLED SKILL", "同梱のスキル")))
            .children(skills)
    }
}

impl BasePanel for AgentsView {
    fn panel_name(&self) -> &'static str {
        "Agents"
    }

    // 閉じる操作は `CloseTab` にそろえる。
    fn closable(&self, _: &App) -> bool {
        false
    }
}

impl Panel for AgentsView {
    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let id = cx.entity_id();
        let title = { tr("Agent Integration", "エージェント連携") };
        crate::tab_close::title(id, title)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_hooks_without_replacing_or_duplicating_them() {
        let template = HOOKS[0].2;
        let existing = r#"{"model": "m", "hooks": {"Stop": [{"matcher": "x", "hooks": []}]}}"#;
        let (merged, added) = with_hooks(existing, template).unwrap();
        assert_eq!(added, 2);
        let value: serde_json::Value = serde_json::from_str(&merged).unwrap();
        assert_eq!(value["model"], "m");
        let found = changes(existing, &merged);
        assert!(found
            .iter()
            .any(|line| line.contains("wsctl hook claude waiting")));
        assert!(!found.iter().any(|line| line.contains("\"model\"")));
        assert_eq!(value["hooks"]["Stop"].as_array().unwrap().len(), 2);
        assert_eq!(with_hooks(&merged, template).unwrap().1, 0);
        assert!(with_hooks("not json", template).is_err());
        assert_eq!(with_hooks("", template).unwrap().1, 2);
    }
}
