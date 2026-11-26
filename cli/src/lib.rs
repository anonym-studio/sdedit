use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    path::PathBuf,
};

pub const MAX_MESSAGE: u64 = 16 * 1024;
pub const PANE_ENV: &str = "APP_PANE_ID";
pub const SOCKET_ENV: &str = "APP_CONTROL_SOCKET";

#[cfg(windows)]
pub mod windows_pipe;

pub fn read_message<T: DeserializeOwned>(stream: impl Read) -> io::Result<T> {
    let mut line = Vec::new();
    BufReader::new(stream.take(MAX_MESSAGE)).read_until(b'\n', &mut line)?;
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
    stream.write_all(&encode_message(message)?)
}

fn encode_message(message: &impl Serialize) -> io::Result<Vec<u8>> {
    let mut line = serde_json::to_vec(message).map_err(io::Error::other)?;
    if line.len() as u64 >= MAX_MESSAGE {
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
    Send {
        pane: String,
        text: String,
    },
    Open {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pane: Option<String>,
        path: PathBuf,
        line: Option<u32>,
        column: Option<u32>,
    },
}

#[derive(Deserialize, Serialize)]
pub struct Response {
    pub error: Option<String>,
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
}
