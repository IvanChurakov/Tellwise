//! Incremental Server-Sent Events parser: bytes in, complete `data` payloads out.
//! Handles lines and UTF-8 characters split across network chunks, CRLF, comments and
//! multi-line data fields.

#[derive(Default)]
pub struct SseParser {
    buf: Vec<u8>,
    data: Vec<String>,
}

impl SseParser {
    /// Feeds raw bytes; returns the `data` of every event completed by them.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.buf.extend_from_slice(bytes);
        let mut events = Vec::new();
        // Only complete lines are decoded, so a UTF-8 character split across chunks waits for
        // its remaining bytes in `buf`.
        while let Some(pos) = self.buf.iter().position(|&b| b == b'\n') {
            let mut line: Vec<u8> = self.buf.drain(..=pos).collect();
            line.pop(); // '\n'
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            let line = String::from_utf8_lossy(&line);
            if line.is_empty() {
                if !self.data.is_empty() {
                    events.push(self.data.join("\n"));
                    self.data.clear();
                }
            } else if let Some(value) = line.strip_prefix("data:") {
                self.data.push(value.strip_prefix(' ').unwrap_or(value).to_owned());
            }
            // `event:`, `id:`, `retry:` and `:` comments carry nothing we need: every Anthropic
            // payload names its own `type`.
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_event() {
        let mut p = SseParser::default();
        assert_eq!(p.push(b"event: ping\ndata: {\"type\":\"ping\"}\n\n"), vec![r#"{"type":"ping"}"#]);
    }

    #[test]
    fn event_split_across_chunks() {
        let mut p = SseParser::default();
        assert!(p.push(b"event: x\nda").is_empty());
        assert!(p.push(b"ta: hel").is_empty());
        assert!(p.push(b"lo\n").is_empty());
        assert_eq!(p.push(b"\n"), vec!["hello"]);
    }

    #[test]
    fn utf8_split_inside_a_character() {
        let bytes = "data: привіт\n\n".as_bytes();
        let mut p = SseParser::default();
        // Split in the middle of the two-byte "р".
        let cut = "data: п".len() + 1;
        assert!(p.push(&bytes[..cut]).is_empty());
        assert_eq!(p.push(&bytes[cut..]), vec!["привіт"]);
    }

    #[test]
    fn crlf_lines() {
        let mut p = SseParser::default();
        assert_eq!(p.push(b"data: a\r\n\r\ndata: b\r\n\r\n"), vec!["a", "b"]);
    }

    #[test]
    fn multi_line_data_and_comments() {
        let mut p = SseParser::default();
        assert_eq!(p.push(b": keep-alive\ndata: one\ndata: two\n\n"), vec!["one\ntwo"]);
    }

    #[test]
    fn data_without_space_and_blank_events_ignored() {
        let mut p = SseParser::default();
        assert_eq!(p.push(b"data:x\n\n\n\nevent: only\n\n"), vec!["x"]);
    }
}
