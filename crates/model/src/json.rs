//! Strict JSON values and encoding for the CLI wire format.
use crate::SourceError;
use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec::Vec,
};
use core::fmt::{self, Write};

/// A JSON value with deterministic object ordering and the original spelling of numbers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Json {
    /// The JSON null literal.
    Null,
    /// A boolean literal.
    Bool(bool),
    /// A number stored as its JSON spelling.
    Number(String),
    /// A decoded Unicode string.
    Text(String),
    /// An array in source order.
    List(Vec<Json>),
    /// An object indexed by field name.
    Object(BTreeMap<String, Json>),
}

impl From<&str> for Json {
    fn from(s: &str) -> Self {
        Self::Text(s.into())
    }
}
impl From<String> for Json {
    fn from(s: String) -> Self {
        Self::Text(s)
    }
}
impl From<usize> for Json {
    fn from(n: usize) -> Self {
        Self::Number(n.to_string())
    }
}
impl From<bool> for Json {
    fn from(b: bool) -> Self {
        Self::Bool(b)
    }
}
impl From<Vec<Json>> for Json {
    fn from(v: Vec<Json>) -> Self {
        Self::List(v)
    }
}
/// Construct an object from named values.
pub fn object<const N: usize>(pairs: [(&str, Json); N]) -> Json {
    Json::Object(pairs.into_iter().map(|(k, v)| (k.into(), v)).collect())
}
/// Collect strings into a JSON array.
pub fn strings<'a>(values: impl IntoIterator<Item = &'a str>) -> Json {
    Json::List(values.into_iter().map(Json::from).collect())
}
impl Json {
    /// Take ownership of an object's fields.
    pub fn into_fields(self) -> Result<BTreeMap<String, Json>, String> {
        match self {
            Self::Object(fields) => Ok(fields),
            _ => Err("expected an object".into()),
        }
    }
    /// Borrow the fields of an object, returning an error for other value types.
    pub fn fields(&self) -> Result<&BTreeMap<String, Json>, String> {
        if let Self::Object(v) = self {
            Ok(v)
        } else {
            Err("expected an object".into())
        }
    }
    /// Borrow the contents of a string value.
    pub fn text(&self) -> Result<&str, String> {
        if let Self::Text(v) = self {
            Ok(v)
        } else {
            Err("expected a string".into())
        }
    }
    /// Borrow the elements of an array.
    pub fn list(&self) -> Result<&[Json], String> {
        if let Self::List(v) = self {
            Ok(v)
        } else {
            Err("expected an array".into())
        }
    }
    /// Read a nonnegative integer representable as a `usize`.
    pub fn natural(&self) -> Result<usize, String> {
        if let Self::Number(n) = self
            && let Ok(v) = n.parse()
        {
            return Ok(v);
        }
        Err("expected a nonnegative integer".into())
    }
    /// Borrow a required object field by name.
    pub fn get(&self, key: &str) -> Result<&Self, String> {
        self.fields()?
            .get(key)
            .ok_or_else(|| format!("missing field '{key}'"))
    }
    /// Reject object fields outside the supplied set of allowed keys.
    pub fn only(&self, keys: &[&str]) -> Result<(), String> {
        for k in self.fields()?.keys() {
            if !keys.contains(&k.as_str()) {
                return Err(format!("unknown field '{k}'"));
            }
        }
        Ok(())
    }
}
impl fmt::Display for Json {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fn quoted(f: &mut fmt::Formatter<'_>, s: &str) -> fmt::Result {
            f.write_char('"')?;
            for c in s.chars() {
                match c {
                    '"' => f.write_str("\\\"")?,
                    '\\' => f.write_str("\\\\")?,
                    '\n' => f.write_str("\\n")?,
                    '\t' => f.write_str("\\t")?,
                    '\r' => f.write_str("\\r")?,
                    c if c < ' ' => write!(f, "\\u{:04x}", c as u32)?,
                    c => f.write_char(c)?,
                }
            }
            f.write_char('"')
        }
        match self {
            Self::Null => f.write_str("null"),
            Self::Bool(b) => b.fmt(f),
            Self::Number(n) => f.write_str(n),
            Self::Text(s) => quoted(f, s),
            Self::List(v) => {
                f.write_char('[')?;
                for (i, x) in v.iter().enumerate() {
                    if i > 0 {
                        f.write_char(',')?
                    }
                    x.fmt(f)?
                }
                f.write_char(']')
            }
            Self::Object(o) => {
                f.write_char('{')?;
                for (i, (k, v)) in o.iter().enumerate() {
                    if i > 0 {
                        f.write_char(',')?
                    }
                    quoted(f, k)?;
                    f.write_char(':')?;
                    v.fmt(f)?
                }
                f.write_char('}')
            }
        }
    }
}
/// Parse one JSON value, rejecting duplicate object keys and trailing data.
pub fn parse(input: &str) -> Result<Json, String> {
    parse_detailed(input).map_err(|error| error.to_string())
}

/// Parse a single JSON value and retain the failing source line.
pub fn parse_detailed(input: &str) -> Result<Json, SourceError> {
    let mut p = Parser { rest: input };
    let result = p.value(0).and_then(|v| {
        p.space();
        if p.rest.is_empty() {
            Ok(v)
        } else {
            Err("trailing data")
        }
    });
    result.map_err(|e| {
        SourceError::at(
            1 + input[..input.len() - p.rest.len()]
                .bytes()
                .filter(|b| *b == b'\n')
                .count(),
            e,
        )
    })
}
struct Parser<'a> {
    rest: &'a str,
}
impl Parser<'_> {
    fn space(&mut self) {
        self.rest = self.rest.trim_start_matches([' ', '\n', '\r', '\t']);
    }
    fn eat(&mut self, s: &str) -> bool {
        if let Some(rest) = self.rest.strip_prefix(s) {
            self.rest = rest;
            true
        } else {
            false
        }
    }
    fn hex(&mut self) -> Result<u16, &'static str> {
        let s = self.rest.get(..4).ok_or("short Unicode escape")?;
        if !s.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("invalid Unicode escape");
        }
        let n = u16::from_str_radix(s, 16).map_err(|_| "invalid Unicode escape")?;
        self.rest = &self.rest[4..];
        Ok(n)
    }
    fn string(&mut self) -> Result<String, &'static str> {
        if !self.eat("\"") {
            return Err("expected a quoted string");
        }
        let mut out = String::new();
        loop {
            let c = self.rest.chars().next().ok_or("unterminated string")?;
            self.rest = &self.rest[c.len_utf8()..];
            match c {
                '"' => return Ok(out),
                '\\' => {
                    let esc = self
                        .rest
                        .as_bytes()
                        .first()
                        .copied()
                        .ok_or("unfinished escape")?;
                    if !esc.is_ascii() {
                        return Err("invalid escape");
                    }
                    self.rest = &self.rest[1..];
                    out.push(match esc {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\x08',
                        b'f' => '\x0c',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let a = self.hex()?;
                            let u = if (0xd800..=0xdbff).contains(&a) {
                                if !self.eat("\\u") {
                                    return Err("missing low surrogate");
                                }
                                let b = self.hex()?;
                                if !(0xdc00..=0xdfff).contains(&b) {
                                    return Err("invalid surrogate pair");
                                }
                                0x10000 + ((u32::from(a) - 0xd800) << 10) + u32::from(b) - 0xdc00
                            } else {
                                u32::from(a)
                            };
                            char::from_u32(u).ok_or("invalid Unicode scalar")?
                        }
                        _ => return Err("invalid escape"),
                    })
                }
                c if c < ' ' => return Err("unescaped control in string"),
                c => out.push(c),
            }
        }
    }
    fn digits(&mut self) -> usize {
        let old = self.rest.len();
        self.rest = self.rest.trim_start_matches(|c: char| c.is_ascii_digit());
        old - self.rest.len()
    }
    fn value(&mut self, depth: usize) -> Result<Json, &'static str> {
        if depth > 64 {
            return Err("JSON nesting exceeds 64 levels");
        }
        self.space();
        if self.eat("{") {
            let mut o = BTreeMap::new();
            self.space();
            if !self.eat("}") {
                loop {
                    self.space();
                    let k = self.string()?;
                    self.space();
                    if !self.eat(":") {
                        return Err("expected ':'");
                    }
                    if o.insert(k, self.value(depth + 1)?).is_some() {
                        return Err("duplicate field");
                    }
                    self.space();
                    if self.eat("}") {
                        break;
                    }
                    if !self.eat(",") {
                        return Err("expected ',' or '}'");
                    }
                }
            }
            return Ok(Json::Object(o));
        }
        if self.eat("[") {
            let mut v = Vec::new();
            self.space();
            if !self.eat("]") {
                loop {
                    v.push(self.value(depth + 1)?);
                    self.space();
                    if self.eat("]") {
                        break;
                    }
                    if !self.eat(",") {
                        return Err("expected ',' or ']'");
                    }
                }
            }
            return Ok(Json::List(v));
        }
        for (s, v) in [
            ("null", Json::Null),
            ("false", false.into()),
            ("true", true.into()),
        ] {
            if self.eat(s) {
                return Ok(v);
            }
        }
        if self.rest.starts_with('"') {
            return self.string().map(Json::Text);
        }
        let original = self.rest;
        self.eat("-");
        if !self.eat("0") && self.digits() == 0 {
            return Err("expected a JSON value");
        }
        if self.eat(".") && self.digits() == 0 {
            return Err("expected fraction digits");
        }
        if self.eat("e") || self.eat("E") {
            if !self.eat("+") {
                self.eat("-");
            }
            if self.digits() == 0 {
                return Err("expected exponent digits");
            }
        }
        Ok(Json::Number(
            original[..original.len() - self.rest.len()].into(),
        ))
    }
}
