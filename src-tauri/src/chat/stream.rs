use super::types::ChatError;
use serde::Deserialize;

pub const MAX_FRAME_BYTES: usize = 64 * 1024;
pub const MAX_TOTAL_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_OUTPUT_CHARS: usize = 64_000;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct RawToolCall {
    pub function: Option<RawToolFunction>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct RawToolFunction {
    pub name: Option<String>,
    pub arguments: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct RawStreamMessage {
    content: Option<String>,
    tool_calls: Option<Vec<RawToolCall>>,
    // Deliberately ignore `thinking`.
}

#[derive(Debug, Deserialize)]
struct RawStreamFrame {
    message: Option<RawStreamMessage>,
    done: Option<bool>,
    prompt_eval_count: Option<u32>,
    eval_count: Option<u32>,
    total_duration: Option<u64>,
    error: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ParsedFrame {
    Delta(String),
    ToolCalls(Vec<RawToolCall>),
    Done {
        prompt_tokens: Option<u32>,
        eval_tokens: Option<u32>,
        total_duration_ms: Option<u64>,
    },
}

pub struct NdjsonParser {
    line_buf: Vec<u8>,
    total_bytes: usize,
    output_chars: usize,
    saw_done: bool,
}

impl NdjsonParser {
    pub fn new() -> Self {
        Self {
            line_buf: Vec::new(),
            total_bytes: 0,
            output_chars: 0,
            saw_done: false,
        }
    }

    pub fn push(&mut self, chunk: &[u8]) -> Result<Vec<ParsedFrame>, ChatError> {
        self.total_bytes = self.total_bytes.saturating_add(chunk.len());
        if self.total_bytes > MAX_TOTAL_RESPONSE_BYTES {
            return Err(ChatError::MalformedStream);
        }
        self.line_buf.extend_from_slice(chunk);

        let mut frames = Vec::new();
        while let Some(pos) = self.line_buf.iter().position(|&b| b == b'\n') {
            if pos > MAX_FRAME_BYTES {
                return Err(ChatError::MalformedStream);
            }
            let line_bytes: Vec<u8> = self.line_buf.drain(..=pos).collect();
            let trimmed = line_bytes.strip_suffix(b"\n").unwrap_or(&line_bytes);
            let trimmed = trimmed.strip_suffix(b"\r").unwrap_or(trimmed);
            if trimmed.is_empty() {
                continue;
            }
            if self.saw_done {
                return Err(ChatError::MalformedStream);
            }
            let text = std::str::from_utf8(trimmed).map_err(|_| ChatError::MalformedStream)?;
            let parsed: RawStreamFrame =
                serde_json::from_str(text).map_err(|_| ChatError::MalformedStream)?;

            if parsed.error.is_some() {
                return Err(ChatError::TransportFailed);
            }

            if let Some(msg) = parsed.message {
                if let Some(content) = msg.content {
                    if !content.is_empty() {
                        self.output_chars =
                            self.output_chars.saturating_add(content.chars().count());
                        if self.output_chars > MAX_OUTPUT_CHARS {
                            return Err(ChatError::MalformedStream);
                        }
                        frames.push(ParsedFrame::Delta(content));
                    }
                }
                if let Some(calls) = msg.tool_calls {
                    if !calls.is_empty() {
                        frames.push(ParsedFrame::ToolCalls(calls));
                    }
                }
            }

            if parsed.done == Some(true) {
                self.saw_done = true;
                frames.push(ParsedFrame::Done {
                    prompt_tokens: parsed.prompt_eval_count,
                    eval_tokens: parsed.eval_count,
                    total_duration_ms: parsed.total_duration.map(|ns| ns / 1_000_000),
                });
            }
        }

        if self.line_buf.len() > MAX_FRAME_BYTES {
            return Err(ChatError::MalformedStream);
        }

        Ok(frames)
    }

    pub fn finish(&self) -> Result<(), ChatError> {
        if !self.line_buf.is_empty() || !self.saw_done {
            return Err(ChatError::PrematureEof);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_split_multibyte_utf8_and_multiple_frames_per_chunk() {
        let mut parser = NdjsonParser::new();
        // Hindi Devanagari "नमस्ते" + JSON split across arbitrary byte boundaries.
        let payload = concat!(
            r#"{"message":{"role":"assistant","content":"नमस्ते ","thinking":"hidden"},"done":false}"#,
            "\n",
            r#"{"message":{"role":"assistant","content":"NEXUS","tool_calls":[{"id":"1"}]},"done":false}"#,
            "\n",
            r#"{"done":true,"prompt_eval_count":12,"eval_count":4,"total_duration":50000000}"#,
            "\n"
        )
        .as_bytes();

        let mut all = Vec::new();
        // Feed 3 bytes at a time to split multi-byte UTF-8 and JSON boundaries.
        for chunk in payload.chunks(3) {
            all.extend(parser.push(chunk).unwrap());
        }
        parser.finish().unwrap();

        assert_eq!(
            all,
            vec![
                ParsedFrame::Delta("नमस्ते ".into()),
                ParsedFrame::Delta("NEXUS".into()),
                ParsedFrame::ToolCalls(vec![RawToolCall { function: None }]),
                ParsedFrame::Done {
                    prompt_tokens: Some(12),
                    eval_tokens: Some(4),
                    total_duration_ms: Some(50),
                }
            ]
        );
    }

    #[test]
    fn rejects_oversized_frame_malformed_json_and_premature_eof() {
        let mut p1 = NdjsonParser::new();
        assert_eq!(
            p1.push(&vec![b'a'; MAX_FRAME_BYTES + 1]),
            Err(ChatError::MalformedStream)
        );

        let mut p2 = NdjsonParser::new();
        assert_eq!(p2.push(b"{not json\n"), Err(ChatError::MalformedStream));

        let mut p3 = NdjsonParser::new();
        p3.push(b"{\"message\":{\"content\":\"hi\"},\"done\":false}\n")
            .unwrap();
        assert_eq!(p3.finish(), Err(ChatError::PrematureEof));
    }
}
