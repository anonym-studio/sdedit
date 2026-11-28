use crate::{
    core::search::{search, SearchResult},
    Workspace,
};
use tauri::State;

#[tauri::command]
pub(crate) async fn search_text(
    workspace: State<'_, Workspace>,
    query: String,
    is_regex: bool,
    case_sensitive: bool,
    whole_word: Option<bool>,
    include: Option<String>,
    exclude: Option<String>,
    replacement: Option<String>,
) -> Result<SearchResult, String> {
    let root = workspace
        .0
        .lock()
        .map_err(|error| error.to_string())?
        .clone()
        .ok_or("No workspace is open.")?;
    tauri::async_runtime::spawn_blocking(move || {
        search(
            &root,
            &query,
            is_regex,
            case_sensitive,
            whole_word.unwrap_or(false),
            include.as_deref(),
            exclude.as_deref(),
            replacement.as_deref(),
        )
    })
    .await
    .map_err(|error| error.to_string())?
}
