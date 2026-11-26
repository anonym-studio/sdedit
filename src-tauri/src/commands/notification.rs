use serde::Deserialize;
use tauri::WebviewWindow;
use tauri_plugin_notification::NotificationExt;

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum TerminalNotification {
    Notice,
    Completed,
    Error,
}

#[tauri::command]
pub(crate) async fn notify_terminal_background(
    window: WebviewWindow,
    kind: TerminalNotification,
) -> Result<(), String> {
    if window.is_focused().map_err(|error| error.to_string())? {
        return Ok(());
    }
    let body = match kind {
        TerminalNotification::Notice => "A terminal requested your attention.",
        TerminalNotification::Completed => "A terminal command completed.",
        TerminalNotification::Error => "A terminal command ended with an error.",
    };
    window
        .notification()
        .builder()
        .title("sdedit")
        .body(body)
        .show()
        .map_err(|error| error.to_string())
}
