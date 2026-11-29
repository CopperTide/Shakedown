//! A server-sent event stream read as its `data` payloads.

use serde_json::Value;

use super::Failure;

/// The most a single event may hold before the stream is given up.
const MAX_EVENT: usize = 8 << 20;

/// Splits a byte stream into the `data` of each event (its lines joined, as the format says).
#[derive(Default)]
struct Decoder {
    buffer: Vec<u8>,
    data: Vec<String>,
}

impl Decoder {
    /// Adds `bytes`; the payloads they complete.
    fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.buffer.extend_from_slice(bytes);
        let mut out = vec![];
        while let Some(end) = self.buffer.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.buffer.drain(..=end).collect();
            let line = String::from_utf8_lossy(&line);
            out.extend(self.line(line.trim_end_matches(['\n', '\r'])));
        }
        out
    }

    /// Takes one line; the payload it ends, if it is the blank line after one.
    fn line(&mut self, line: &str) -> Option<String> {
        if line.is_empty() {
            let done = std::mem::take(&mut self.data);
            return (!done.is_empty()).then(|| done.join("\n"));
        }
        if let Some(data) = line.strip_prefix("data:") {
            self.data
                .push(data.strip_prefix(' ').unwrap_or(data).to_string());
        }
        None
    }

    fn size(&self) -> usize {
        self.buffer.len() + self.data.iter().map(String::len).sum::<usize>()
    }
}

/// Reads `response` to its end, or until `on` says it has all (`false`), giving it each event's
/// JSON. Comments, other fields and payloads that aren't JSON (`[DONE]`) are skipped.
pub(super) async fn each(
    mut response: reqwest::Response,
    mut on: impl FnMut(&Value) -> Result<bool, Failure>,
) -> Result<(), Failure> {
    let mut decoder = Decoder::default();
    loop {
        let read = response.chunk().await.map_err(|e| {
            let why = e.without_url();
            Failure::passing(format!("The model's answer was cut off: {why}"))
        })?;
        let Some(chunk) = read else { return Ok(()) };
        for data in decoder.push(&chunk) {
            let Ok(event) = serde_json::from_str(&data) else {
                continue;
            };
            if !on(&event)? {
                return Ok(());
            }
        }
        if decoder.size() > MAX_EVENT {
            return Err(Failure::fatal(
                "The model sent an answer that is too large.",
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An event may arrive in pieces, cut anywhere (inside a character too).
    #[test]
    fn events_split_across_chunks_come_out_whole() {
        let stream = "event: x\r\ndata: {\"t\":\"é\"}\r\n\r\n: ping\n\ndata: a\ndata: b\n\n";
        for size in 1..stream.len() {
            let mut d = Decoder::default();
            let out: Vec<String> = (stream.as_bytes().chunks(size))
                .flat_map(|c| d.push(c))
                .collect();
            assert_eq!(out, ["{\"t\":\"é\"}", "a\nb"], "chunks of {size}");
        }
    }
}
