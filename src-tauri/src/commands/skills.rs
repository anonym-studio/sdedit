use crate::{
    core::{
        agent_skills::{self, SkillInstallState, SkillTargetInfo},
        i18n::{self, AppLanguage},
    },
    Workspace,
};
use std::path::PathBuf;
use tauri::{Manager, State};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};

fn current_workspace_root(workspace: &Workspace) -> Option<PathBuf> {
    workspace.0.lock().ok().and_then(|guard| guard.clone())
}

fn current_home_dir(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path().home_dir().ok()
}

#[tauri::command]
pub(crate) fn agent_skill_status(
    app: tauri::AppHandle,
    workspace: State<'_, Workspace>,
) -> Vec<SkillTargetInfo> {
    let ws = current_workspace_root(&workspace);
    let home = current_home_dir(&app);
    agent_skills::list_status(ws.as_deref(), home.as_deref())
}

#[tauri::command]
pub(crate) async fn agent_skill_install(
    app: tauri::AppHandle,
    workspace: State<'_, Workspace>,
    lang: State<'_, AppLanguage>,
    target_id: String,
) -> Result<Option<SkillTargetInfo>, String> {
    let ws = current_workspace_root(&workspace);
    let home = current_home_dir(&app);
    let info = agent_skills::target_status(&target_id, ws.as_deref(), home.as_deref())?;
    let modified = info.state == SkillInstallState::Modified;
    let message = i18n::confirm_skill_install(lang.is_ja(), &info.target_path, modified);
    if !app
        .dialog()
        .message(message)
        .buttons(MessageDialogButtons::OkCancel)
        .blocking_show()
    {
        return Ok(None);
    }
    let updated = agent_skills::install(&target_id, ws.as_deref(), home.as_deref(), modified)?;
    Ok(Some(updated))
}
