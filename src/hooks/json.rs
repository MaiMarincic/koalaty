//! JSON for settings files that belong to someone else.
//!
//! A value read here prints back as it was written: objects keep the order of
//! their keys, and a number or a string keeps its own spelling, so
//! `123456789012345678901234567890`, `1e5` and `"\u00e9"` come back unchanged.
//! `Document` also knows where each key of the top object is in the text, so
//! one value can be replaced and every other byte of the file stays.

use anyhow::{Result, bail};

/// A string, with the spelling it had in the file when it came from one.
#[derive(Clone, Debug)]
pub struct Text {
    pub value: String,
    /// The token as written, quotes included.
    raw: Option<String>,
}

impl PartialEq for Text {
    fn eq(&self, other: &Text) -> bool {
        self.value == other.value
    }
}

impl From<&str> for Text {
    fn from(value: &str) -> Text {
        Text { value: value.to_string(), raw: None }
    }
}

/// A JSON value. Two are equal when they mean the same, however they are
/// spelled or laid out, and whatever order the keys of an object are in.
#[derive(Clone, Debug)]
pub enum Json {
    Null,
    Bool(bool),
    /// The number as written.
    Number(String),
    Text(Text),
    List(Vec<Json>),
    Object(Vec<(Text, Json)>),
}

impl PartialEq for Json {
    fn eq(&self, other: &Json) -> bool {
        match (self, other) {
            (Json::Null, Json::Null) => true,
            (Json::Bool(a), Json::Bool(b)) => a == b,
            (Json::Number(a), Json::Number(b)) => a == b,
            (Json::Text(a), Json::Text(b)) => a == b,
            (Json::List(a), Json::List(b)) => a == b,
            (Json::Object(a), Json::Object(b)) => {
                let has = |(key, value): &(Text, Json)| b.iter().any(|(k, v)| k == key && v == value);
                a.len() == b.len() && a.iter().all(has)
            }
            _ => false,
        }
    }
}

/// Whether a text is a number as JSON spells one. However long: it is kept as text.
fn is_number(text: &str) -> bool {
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    let text = text.strip_prefix('-').unwrap_or(text);
    let (mantissa, exponent) = match text.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, Some(exponent)),
        None => (text, None),
    };
    let (whole, part) = match mantissa.split_once('.') {
        Some((whole, part)) => (whole, Some(part)),
        None => (mantissa, None),
    };
    let exponent = exponent.is_none_or(|exponent| digits(exponent.strip_prefix(['+', '-']).unwrap_or(exponent)));
    digits(whole) && (whole == "0" || !whole.starts_with('0')) && part.is_none_or(digits) && exponent
}

/// How deep values may nest. Deeper than any settings file, and it keeps the reader's stack small.
const DEPTH: usize = 128;

struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl Reader<'_> {
    fn fail<T>(&self, what: &str) -> Result<T> {
        let line = self.text[..self.at.min(self.text.len())].matches('\n').count() + 1;
        bail!("{what} in line {line}")
    }

    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn word(&mut self, word: &str, value: Json) -> Result<Json> {
        if !self.text[self.at..].starts_with(word) {
            return self.fail("unexpected text");
        }
        self.at += word.len();
        Ok(value)
    }

    fn number(&mut self) -> Result<Json> {
        let start = self.at;
        while matches!(self.peek(), Some(b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E')) {
            self.at += 1;
        }
        let raw = &self.text[start..self.at];
        if !is_number(raw) {
            return self.fail("a bad number");
        }
        Ok(Json::Number(raw.to_string()))
    }

    fn string(&mut self) -> Result<Text> {
        let start = self.at;
        self.at += 1;
        loop {
            match self.peek() {
                None => return self.fail("a string without an end"),
                Some(b'"') => break,
                Some(b'\\') => self.at += 2,
                Some(_) => self.at += 1,
            }
        }
        self.at += 1;
        let Some(raw) = self.text.get(start..self.at) else { return self.fail("a string without an end") };
        match serde_json::from_str::<String>(raw) {
            Ok(value) => Ok(Text { value, raw: Some(raw.to_string()) }),
            Err(_) => {
                self.at = start;
                self.fail("a bad string")
            }
        }
    }

    fn value(&mut self, depth: usize) -> Result<Json> {
        if depth > DEPTH {
            return self.fail("too many levels");
        }
        self.space();
        match self.peek() {
            Some(b'{') => Ok(Json::Object(self.object(depth)?.into_iter().map(|m| (m.key, m.value)).collect())),
            Some(b'[') => {
                self.at += 1;
                let mut items = Vec::new();
                loop {
                    self.space();
                    if self.peek() == Some(b']') && items.is_empty() {
                        break;
                    }
                    items.push(self.value(depth + 1)?);
                    self.space();
                    match self.peek() {
                        Some(b',') => self.at += 1,
                        Some(b']') => break,
                        _ => return self.fail("a list without an end"),
                    }
                }
                self.at += 1;
                Ok(Json::List(items))
            }
            Some(b'"') => Ok(Json::Text(self.string()?)),
            Some(b't') => self.word("true", Json::Bool(true)),
            Some(b'f') => self.word("false", Json::Bool(false)),
            Some(b'n') => self.word("null", Json::Null),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(_) => self.fail("unexpected text"),
            None => self.fail("the text ends early"),
        }
    }

    /// An object, from its `{` to after its `}`, with where each member is.
    fn object(&mut self, depth: usize) -> Result<Vec<Member>> {
        self.at += 1;
        let mut members = Vec::new();
        loop {
            self.space();
            match self.peek() {
                Some(b'}') if members.is_empty() => break,
                Some(b'"') => {}
                _ => return self.fail("a key was expected"),
            }
            let key_at = self.at;
            let key = self.string()?;
            self.space();
            if self.peek() != Some(b':') {
                return self.fail("a key without a value");
            }
            self.at += 1;
            self.space();
            let value_at = self.at;
            let value = self.value(depth + 1)?;
            members.push(Member { key, value, key_at, value_at, end: self.at });
            self.space();
            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b'}') => break,
                _ => return self.fail("an object without an end"),
            }
        }
        self.at += 1;
        Ok(members)
    }
}

/// A key of an object with its value, and where they are in the text.
pub struct Member {
    pub key: Text,
    pub value: Json,
    /// Where the key's quote is.
    pub key_at: usize,
    pub value_at: usize,
    /// Just after the value.
    pub end: usize,
}

/// A file whose top level is an object, with where its members are.
pub struct Document {
    /// Where the object's `{` is.
    pub open: usize,
    /// Where its `}` is.
    pub close: usize,
    pub members: Vec<Member>,
}

impl Document {
    pub fn parse(text: &str) -> Result<Document> {
        let mut reader = Reader { text, at: 0 };
        reader.space();
        if reader.peek() != Some(b'{') {
            return reader.fail("its top level is not an object: unexpected text");
        }
        let open = reader.at;
        let members = reader.object(0)?;
        let close = reader.at - 1;
        reader.space();
        if reader.at != text.len() {
            return reader.fail("text after the end");
        }
        Ok(Document { open, close, members })
    }
}

impl Json {
    pub fn parse(text: &str) -> Result<Json> {
        let mut reader = Reader { text, at: 0 };
        let value = reader.value(0)?;
        reader.space();
        if reader.at != text.len() {
            return reader.fail("text after the end");
        }
        Ok(value)
    }

    /// As text. With `indent` on lines of their own, each nested level one
    /// `indent` deeper and every line after the first behind `margin`.
    /// Without, on one line.
    pub fn print(&self, indent: Option<&str>, margin: &str) -> String {
        let mut out = String::new();
        self.write(&mut out, indent, margin, 0);
        out
    }

    fn write(&self, out: &mut String, indent: Option<&str>, margin: &str, depth: usize) {
        let line = |out: &mut String, depth: usize| {
            if let Some(indent) = indent {
                out.push('\n');
                out.push_str(margin);
                out.push_str(&indent.repeat(depth));
            }
        };
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(value) => out.push_str(if *value { "true" } else { "false" }),
            Json::Number(raw) => out.push_str(raw),
            Json::Text(text) => text.write(out),
            Json::List(items) if items.is_empty() => out.push_str("[]"),
            Json::Object(fields) if fields.is_empty() => out.push_str("{}"),
            Json::List(items) => {
                out.push('[');
                for (n, item) in items.iter().enumerate() {
                    if n > 0 {
                        out.push(',');
                    }
                    line(out, depth + 1);
                    item.write(out, indent, margin, depth + 1);
                }
                line(out, depth);
                out.push(']');
            }
            Json::Object(fields) => {
                out.push('{');
                for (n, (key, value)) in fields.iter().enumerate() {
                    if n > 0 {
                        out.push(',');
                    }
                    line(out, depth + 1);
                    key.write(out);
                    out.push_str(if indent.is_some() { ": " } else { ":" });
                    value.write(out, indent, margin, depth + 1);
                }
                line(out, depth);
                out.push('}');
            }
        }
    }

    /// The same value with `from` replaced by `to` in every string.
    pub fn replaced(&self, from: &str, to: &str) -> Json {
        match self {
            Json::Text(text) if text.value.contains(from) => Json::Text(text.value.replace(from, to).as_str().into()),
            Json::List(items) => Json::List(items.iter().map(|item| item.replaced(from, to)).collect()),
            Json::Object(fields) => {
                Json::Object(fields.iter().map(|(k, v)| (k.clone(), v.replaced(from, to))).collect())
            }
            other => other.clone(),
        }
    }
}

impl Text {
    fn write(&self, out: &mut String) {
        match &self.raw {
            Some(raw) => out.push_str(raw),
            None => out.push_str(&serde_json::Value::String(self.value.clone()).to_string()),
        }
    }
}

/// The value of a key in an object's fields.
pub fn field<'a>(fields: &'a mut [(Text, Json)], key: &str) -> Option<&'a mut Json> {
    fields.iter_mut().find(|(k, _)| k.value == key).map(|(_, v)| v)
}
