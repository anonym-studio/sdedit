use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    path::PathBuf,
};

pub const MAX_MESSAGE: u64 = 16 * 1024;
pub const MAX_RESPONSE: u64 = 256 * 1024;
pub const PANE_ENV: &str = "APP_PANE_ID";
pub const SOCKET_ENV: &str = "APP_CONTROL_SOCKET";

#[cfg(windows)]
pub mod windows_pipe;

pub fn read_message<T: DeserializeOwned>(stream: impl Read) -> io::Result<T> {
    read_bounded_message(stream, MAX_MESSAGE)
}

pub fn read_response(stream: impl Read) -> io::Result<Response> {
    read_bounded_message(stream, MAX_RESPONSE)
}

fn read_bounded_message<T: DeserializeOwned>(stream: impl Read, limit: u64) -> io::Result<T> {
    let mut line = Vec::new();
    BufReader::new(stream.take(limit)).read_until(b'\n', &mut line)?;
    decode_message(line)
}

fn decode_message<T: DeserializeOwned>(mut line: Vec<u8>) -> io::Result<T> {
    if line.pop() != Some(b'\n') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Missing newline or message exceeds size limit.",
        ));
    }
    serde_json::from_slice(&line).map_err(io::Error::other)
}

pub fn write_message(mut stream: impl Write, message: &impl Serialize) -> io::Result<()> {
    stream.write_all(&encode_message(message, MAX_MESSAGE)?)
}

pub fn write_response(mut stream: impl Write, response: &Response) -> io::Result<()> {
    stream.write_all(&encode_message(response, MAX_RESPONSE)?)
}

fn encode_message(message: &impl Serialize, limit: u64) -> io::Result<Vec<u8>> {
    let mut line = serde_json::to_vec(message).map_err(io::Error::other)?;
    if line.len() as u64 >= limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Message is too large.",
        ));
    }
    line.push(b'\n');
    Ok(line)
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Request {
    Ping,
    List,
    Status {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pane: Option<String>,
    },
    Split {
        pane: String,
        direction: Direction,
        cwd: PathBuf,
        launch: Option<Launch>,
    },
    Notify {
        pane: String,
        kind: NoticeKind,
        message: String,
    },
    /// US1: Claude Code がステータスラインに渡した利用枠
    Usage {
        pane: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        five_hour: Option<UsageWindow>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seven_day: Option<UsageWindow>,
    },
    Send {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pane: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<String>,
        text: String,
        #[serde(default)]
        enter: bool,
    },
    Open {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pane: Option<String>,
        path: PathBuf,
        line: Option<u32>,
        column: Option<u32>,
    },
}

/// 使用率（0〜100）と、エポック秒のリセット時刻
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct UsageWindow {
    pub used_percent: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct TerminalSummary {
    pub id: String,
    pub title: String,
    pub allow_enter: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub elapsed_secs: Option<u64>,
}

#[derive(Debug, Default, Deserialize, Serialize)]
pub struct Response {
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pane: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminals: Option<Vec<TerminalSummary>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<TerminalSummary>,
}

impl Response {
    pub fn ok() -> Self {
        Self::default()
    }

    pub fn err(message: impl Into<String>) -> Self {
        Self {
            error: Some(message.into()),
            pane: None,
            terminals: None,
            status: None,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NoticeKind {
    Notice,
    Completed,
    Error,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Left,
    Right,
    Above,
    Below,
}

#[derive(Deserialize, Serialize)]
pub struct Launch {
    pub program: String,
    pub args: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_frames_including_the_required_newline() {
        let value = "x".repeat(MAX_MESSAGE as usize - 3);
        let mut frame = Vec::new();
        write_message(&mut frame, &value).unwrap();
        assert_eq!(frame.len() as u64, MAX_MESSAGE);
        assert_eq!(read_message::<String>(&frame[..]).unwrap(), value);
        assert!(read_message::<String>(&frame[..frame.len() - 1]).is_err());
        assert!(write_message(Vec::new(), &(value + "x")).is_err());
        frame.insert(1, b'x');
        assert!(read_message::<String>(&frame[..]).is_err());
    }

    #[test]
    fn serializes_optional_response_fields_cleanly() {
        let ok_json = serde_json::to_string(&Response::ok()).unwrap();
        assert_eq!(ok_json, r#"{"error":null}"#);
        let list_res = Response {
            error: None,
            pane: None,
            terminals: Some(vec![TerminalSummary {
                id: "abc".into(),
                title: "agent".into(),
                allow_enter: true,
                state: Some("waiting".into()),
                elapsed_secs: Some(12),
            }]),
            status: None,
        };
        let decoded: Response =
            serde_json::from_str(&serde_json::to_string(&list_res).unwrap()).unwrap();
        assert_eq!(decoded.terminals.unwrap().len(), 1);
    }

    #[test]
    fn accepts_large_terminal_list_responses_but_rejects_large_requests() {
        let response = Response {
            terminals: Some(
                (0..64)
                    .map(|index| TerminalSummary {
                        id: format!("pane-{index}"),
                        title: "日本語".repeat(120),
                        allow_enter: false,
                        state: Some("running".into()),
                        elapsed_secs: Some(0),
                    })
                    .collect(),
            ),
            ..Response::ok()
        };
        let mut frame = Vec::new();
        write_response(&mut frame, &response).unwrap();
        assert!(frame.len() as u64 > MAX_MESSAGE);
        assert_eq!(
            read_response(&frame[..]).unwrap().terminals.unwrap().len(),
            64
        );
        let too_large_request = Request::Notify {
            pane: "p".into(),
            kind: NoticeKind::Notice,
            message: "x".repeat(MAX_MESSAGE as usize),
        };
        assert!(write_message(Vec::new(), &too_large_request).is_err());
    }
}
