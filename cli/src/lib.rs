use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const MAX_MESSAGE: u64 = 16 * 1024;
pub const SOCKET_ENV: &str = "APP_CONTROL_SOCKET";

#[derive(Deserialize, Serialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Request {
    Ping,
    Open {
        path: PathBuf,
        line: Option<u32>,
        column: Option<u32>,
    },
}

#[derive(Deserialize, Serialize)]
pub struct Response {
    pub error: Option<String>,
}
