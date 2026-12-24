//! 言語サーバーとの JSON-RPC の読み書き（LS2）。`Content-Length` で区切る

use serde_json::Value;
use std::io::{self, BufRead, Write};

/// 応答1件の上限。壊れた長さの指定で、大きな領域を確保しない
const MAX_MESSAGE_BYTES: usize = 64 * 1024 * 1024;

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_owned())
}

/// 次のメッセージを読む。相手が閉じた場合は `None`
pub(super) fn read_message(reader: &mut impl BufRead) -> io::Result<Option<Value>> {
    let mut length = None;
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let header = line.trim_end();
        if header.is_empty() {
            if length.is_some() {
                break;
            }
            continue;
        }
        if let Some((name, value)) = header.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse::<usize>().ok();
            }
        }
    }
    let length = length.ok_or_else(|| invalid("missing Content-Length"))?;
    if length > MAX_MESSAGE_BYTES {
        return Err(invalid("the message is too large"));
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    serde_json::from_slice(&body)
        .map(Some)
        .map_err(|error| invalid(&error.to_string()))
}

pub(super) fn write_message(writer: &mut impl Write, message: &Value) -> io::Result<()> {
    let body = serde_json::to_vec(message)?;
    write!(writer, "Content-Length: {}\r\n\r\n", body.len())?;
    writer.write_all(&body)?;
    writer.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ls2_reads_back_what_it_writes() {
        let mut bytes = Vec::new();
        let first = json!({"method": "a", "params": {"text": "日本語 😀"}});
        let second = json!({"id": 1, "result": null});
        write_message(&mut bytes, &first).unwrap();
        write_message(&mut bytes, &second).unwrap();
        let mut reader = io::Cursor::new(bytes);
        assert_eq!(read_message(&mut reader).unwrap(), Some(first));
        assert_eq!(read_message(&mut reader).unwrap(), Some(second));
        assert_eq!(read_message(&mut reader).unwrap(), None);
    }

    #[test]
    fn ls2_rejects_a_broken_message() {
        let huge = format!("Content-Length: {}\r\n\r\n", usize::MAX);
        for input in [
            huge.as_str(),
            "Content-Length: 3\r\n\r\n{{{",
            "Content-Length: 9\r\n\r\n{}",
        ] {
            assert!(read_message(&mut io::Cursor::new(input.as_bytes())).is_err());
        }
        // 他のヘッダーがあっても読める
        let input = "Content-Type: x\r\ncontent-length: 2\r\n\r\n{}";
        assert_eq!(
            read_message(&mut io::Cursor::new(input.as_bytes())).unwrap(),
            Some(json!({}))
        );
    }
}
