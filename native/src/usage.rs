//! エージェントの使用量の表示と、Claude Code の `statusLine` の設定（AG-16）。
//! 値は各 CLI が出した使用率だけで、推定しない。

use serde_json::Value;

/// 前面のプロセス名から、エージェントを判定する（`core::usage::Agent` の表記）。
pub fn agent_for_process(process: &str) -> Option<&'static str> {
    match process.to_ascii_lowercase().as_str() {
        "claude" => Some("claude"),
        "codex" => Some("codex"),
        "agy" => Some("antigravity"),
        _ => None,
    }
}

fn remaining(resets_at: i64, now: i64) -> String {
    let minutes = ((resets_at - now).max(0) + 59) / 60;
    let minutes = minutes.max(1);
    let (days, hours) = (minutes / 1440, (minutes / 60) % 24);
    match (days, hours) {
        (0, 0) => format!("{minutes}m"),
        (0, _) => format!("{hours}h {}m", minutes % 60),
        _ => format!("{days}d {hours}h"),
    }
}

/// 枠1つ分の使用量。
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub name: String,
    pub percent: i64,
    /// リセットまでの時間。
    pub remaining: Option<String>,
}

/// `snapshot` の中の `agent` の枠。リセットの時刻を過ぎた割合は分からないので出さない。
pub fn items(snapshot: &Value, agent: &str, now: i64) -> Vec<Item> {
    let groups = snapshot
        .as_array()
        .into_iter()
        .flatten()
        .find(|usage| usage["agent"] == agent)
        .and_then(|usage| usage["groups"].as_array());
    let windows = groups
        .into_iter()
        .flatten()
        .filter_map(|group| group["windows"].as_array())
        .flatten();
    windows
        .filter_map(|window| {
            let resets = window["resetsAt"].as_i64();
            if resets.is_some_and(|at| at <= now) {
                return None;
            }
            let name = match window["minutes"].as_u64() {
                Some(300) => "5h".to_owned(),
                Some(10_080) => crate::i18n::tr("week", "週").to_owned(),
                minutes => window["label"]
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("{}m", minutes.unwrap_or(0))),
            };
            // 100% に達していない値を 100% と表示しないように、切り捨てる。
            let percent = (window["usedPercent"].as_f64()? + 1e-6).floor() as i64;
            Some(Item {
                name,
                percent,
                remaining: resets.map(|at| remaining(at, now)),
            })
        })
        .collect()
}

/// `items` をステータスバーの1行にする。値がなければ `None`。
pub fn line(snapshot: &Value, agent: &str, now: i64) -> Option<String> {
    let parts: Vec<_> = items(snapshot, agent, now)
        .into_iter()
        .map(|item| match item.remaining {
            Some(left) => format!("{} {}% ({left})", item.name, item.percent),
            None => format!("{} {}%", item.name, item.percent),
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join("  "))
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|time| time.as_secs() as i64)
        .unwrap_or_default()
}

const MARK: &str = "wsctl statusline claude";

/// Claude Code の設定に、使用量を送る `statusLine` を加えた内容。
/// 設定は sdedit の外の端末にも効くため、外では元のコマンドを直接実行する。
pub fn with_status_line(existing: &str) -> Result<String, String> {
    let mut settings: Value = match existing.trim() {
        "" => Value::Object(Default::default()),
        text => serde_json::from_str(text).map_err(|error| format!("Invalid JSON: {error}"))?,
    };
    let object = settings
        .as_object_mut()
        .ok_or("Existing settings must be a JSON object.")?;
    let mut status = match object.get("statusLine") {
        None => Default::default(),
        Some(Value::Object(status)) => status.clone(),
        Some(_) => return Err("Existing \"statusLine\" must be a JSON object.".into()),
    };
    let command = match status.get("command") {
        None => String::new(),
        Some(Value::String(command)) => command.clone(),
        Some(_) => return Err("Existing statusLine.command must be a string.".into()),
    };
    if command.contains(MARK) {
        return Ok(existing.to_owned());
    }
    let inside = "[ -n \"$APP_PANE_ID\" ] && command -v wsctl >/dev/null 2>&1";
    let next = if command.trim().is_empty() {
        format!("if {inside}; then {MARK}; fi")
    } else {
        let quoted = command.replace('\'', "'\\''");
        format!("c='{quoted}'; if {inside}; then {MARK} \"$c\"; else sh -c \"$c\"; fi")
    };
    status.insert("type".into(), "command".into());
    status.insert("command".into(), next.into());
    object.insert("statusLine".into(), status.into());
    serde_json::to_string_pretty(&settings)
        .map(|text| text + "\n")
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn shows_only_windows_that_have_not_reset() {
        let snapshot = json!([{"agent": "claude", "groups": [{"name": null, "windows": [
            {"minutes": 300, "label": null, "usedPercent": 99.9, "resetsAt": 1000 + 7800},
            {"minutes": 10080, "label": null, "usedPercent": 10.0, "resetsAt": 500}
        ]}]}]);
        assert_eq!(
            line(&snapshot, "claude", 1000).as_deref(),
            Some("5h 99% (2h 10m)")
        );
        assert_eq!(line(&snapshot, "codex", 1000), None);
    }

    #[test]
    fn keeps_an_existing_status_line_command() {
        let merged =
            with_status_line(r#"{"model":"x","statusLine":{"command":"echo 'hi'"}}"#).unwrap();
        let value: Value = serde_json::from_str(&merged).unwrap();
        assert_eq!(value["model"], "x");
        let command = value["statusLine"]["command"].as_str().unwrap();
        assert!(command.starts_with("c='echo '\\''hi'\\'''; if "));
        // 2回目は変えない。
        assert_eq!(with_status_line(&merged).unwrap(), merged);
        assert!(with_status_line("[]").is_err());
    }
}
