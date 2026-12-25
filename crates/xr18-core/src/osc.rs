//! Minimal OSC 1.0 codec covering what X AIR mixers use.
//!
//! Decoding treats input as hostile: every read is bounds-checked and malformed
//! packets return an error, never a panic.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// A parameter value. Serialises to a bare JSON number or string.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Int(i32),
    Float(f32),
    Text(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Arg {
    Value(Value),
    Blob(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub address: String,
    pub args: Vec<Arg>,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum OscError {
    #[error("packet ended early")]
    Truncated,
    #[error("text is not valid")]
    BadText,
    #[error("address must start with '/'")]
    BadAddress,
    #[error("unsupported argument type '{0}'")]
    UnsupportedType(char),
}

impl Message {
    /// A message with no arguments, which X AIR treats as "read this value".
    pub fn query(address: impl Into<String>) -> Self {
        Self { address: address.into(), args: Vec::new() }
    }

    pub fn with(address: impl Into<String>, value: Value) -> Self {
        Self { address: address.into(), args: vec![Arg::Value(value)] }
    }

    pub fn with_all(address: impl Into<String>, values: impl IntoIterator<Item = Value>) -> Self {
        Self { address: address.into(), args: values.into_iter().map(Arg::Value).collect() }
    }

    /// All arguments, when they are plain values.
    pub fn values(&self) -> Option<Vec<Value>> {
        let plain = |arg: &Arg| match arg {
            Arg::Value(value) => Some(value.clone()),
            Arg::Blob(_) => None,
        };
        self.args.iter().map(plain).collect()
    }

    /// The first argument, when it is a plain value.
    pub fn value(&self) -> Option<&Value> {
        match self.args.first() {
            Some(Arg::Value(v)) => Some(v),
            _ => None,
        }
    }

    pub fn text(&self, index: usize) -> Option<&str> {
        match self.args.get(index) {
            Some(Arg::Value(Value::Text(t))) => Some(t),
            _ => None,
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(64);
        put_text(&mut out, &self.address);
        if self.args.is_empty() {
            return out;
        }
        let mut tags = String::from(",");
        for arg in &self.args {
            tags.push(match arg {
                Arg::Value(Value::Int(_)) => 'i',
                Arg::Value(Value::Float(_)) => 'f',
                Arg::Value(Value::Text(_)) => 's',
                Arg::Blob(_) => 'b',
            });
        }
        put_text(&mut out, &tags);
        for arg in &self.args {
            match arg {
                Arg::Value(Value::Int(v)) => out.extend(v.to_be_bytes()),
                Arg::Value(Value::Float(v)) => out.extend(v.to_be_bytes()),
                Arg::Value(Value::Text(v)) => put_text(&mut out, v),
                Arg::Blob(bytes) => {
                    out.extend((bytes.len() as u32).to_be_bytes());
                    out.extend(bytes);
                    out.resize(out.len().next_multiple_of(4), 0);
                }
            }
        }
        out
    }

    pub fn decode(packet: &[u8]) -> Result<Self, OscError> {
        let mut reader = Reader { rest: packet };
        let address = reader.text()?;
        if !address.starts_with('/') {
            return Err(OscError::BadAddress);
        }
        if reader.rest.is_empty() {
            return Ok(Self { address, args: Vec::new() });
        }
        let tags = reader.text()?;
        let mut args = Vec::new();
        for tag in tags.chars().skip(1) {
            args.push(match tag {
                'i' => Arg::Value(Value::Int(i32::from_be_bytes(reader.word()?))),
                'f' => Arg::Value(Value::Float(f32::from_be_bytes(reader.word()?))),
                's' => Arg::Value(Value::Text(reader.text()?)),
                'b' => {
                    let len = u32::from_be_bytes(reader.word()?) as usize;
                    Arg::Blob(reader.padded(len)?.to_vec())
                }
                other => return Err(OscError::UnsupportedType(other)),
            });
        }
        Ok(Self { address, args })
    }
}

fn put_text(out: &mut Vec<u8>, text: &str) {
    // An embedded NUL would silently cut the message short on the mixer.
    out.extend(text.bytes().filter(|b| *b != 0));
    out.push(0);
    out.resize(out.len().next_multiple_of(4), 0);
}

struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], OscError> {
        let (head, tail) = self.rest.split_at_checked(len).ok_or(OscError::Truncated)?;
        self.rest = tail;
        Ok(head)
    }

    /// Reads `len` bytes plus padding. Tolerates missing padding at the very end.
    fn padded(&mut self, len: usize) -> Result<&'a [u8], OscError> {
        let data = self.take(len)?;
        let pad = (4 - len % 4) % 4;
        self.rest = self.rest.get(pad..).unwrap_or_default();
        Ok(data)
    }

    fn word(&mut self) -> Result<[u8; 4], OscError> {
        let bytes = self.take(4)?;
        bytes.try_into().map_err(|_| OscError::Truncated)
    }

    fn text(&mut self) -> Result<String, OscError> {
        let end = self.rest.iter().position(|b| *b == 0).ok_or(OscError::Truncated)?;
        let bytes = self.padded(end + 1)?;
        std::str::from_utf8(&bytes[..end]).map(str::to_owned).map_err(|_| OscError::BadText)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_example_in_behringers_document() {
        let message = Message {
            address: "/meters".into(),
            args: vec![Arg::Value(Value::Text("/meters/0".into())), Arg::Value(Value::Int(8))],
        };
        let expected: [u8; 28] = [
            0x2f, 0x6d, 0x65, 0x74, 0x65, 0x72, 0x73, 0x00, 0x2c, 0x73, 0x69, 0x00, 0x2f, 0x6d,
            0x65, 0x74, 0x65, 0x72, 0x73, 0x2f, 0x30, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x08,
        ];
        assert_eq!(message.encode(), expected);
        assert_eq!(Message::decode(&expected).unwrap(), message);
    }

    #[test]
    fn every_type_survives_a_round_trip() {
        let message = Message {
            address: "/ch/01/x".into(),
            args: vec![
                Arg::Value(Value::Float(0.75)),
                Arg::Value(Value::Int(-3)),
                Arg::Value(Value::Text("Soprano é".into())),
                Arg::Blob(vec![1, 2, 3, 4, 5]),
            ],
        };
        assert_eq!(Message::decode(&message.encode()).unwrap(), message);
    }

    #[test]
    fn garbage_never_panics() {
        let mut seed = 0x2545_f491_u32;
        for len in 0..2_000 {
            let bytes: Vec<u8> = (0..len % 97)
                .map(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    seed as u8
                })
                .collect();
            let _ = Message::decode(&bytes);
        }
        // A blob claiming to be 4 GB long.
        let mut evil = b"/a\0\0,b\0\0".to_vec();
        evil.extend([0xff; 4]);
        assert_eq!(Message::decode(&evil), Err(OscError::Truncated));
    }

    #[test]
    fn truncating_a_valid_packet_never_panics() {
        let full = Message::with("/ch/01/config/name", Value::Text("Bass".into())).encode();
        for cut in 0..full.len() {
            let _ = Message::decode(&full[..cut]);
        }
    }
}
