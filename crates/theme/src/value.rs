use crate::TrustedHtml;
use alloc::{collections::BTreeMap, rc::Rc, string::String, vec::Vec};
/// A typed value available to a theme template.
#[derive(Debug, Clone, Default)]
pub enum Value {
    /// An absent field or empty template value.
    #[default]
    Empty,
    /// Author text escaped on interpolation.
    Text(Rc<str>),
    /// A nonnegative count or dimension.
    Number(usize),
    /// Markup produced by the renderer.
    Html(Rc<TrustedHtml>),
    /// Values available to an iteration block.
    List(Rc<[Value]>),
    /// Named fields for dotted lookups.
    Object(Rc<BTreeMap<String, Value>>),
}
impl From<&str> for Value {
    fn from(s: &str) -> Self {
        Self::Text(s.into())
    }
}
impl From<String> for Value {
    fn from(s: String) -> Self {
        Self::Text(s.into())
    }
}
impl From<usize> for Value {
    fn from(n: usize) -> Self {
        Self::Number(n)
    }
}
impl From<TrustedHtml> for Value {
    fn from(h: TrustedHtml) -> Self {
        Self::Html(Rc::new(h))
    }
}
impl From<Vec<Value>> for Value {
    fn from(v: Vec<Value>) -> Self {
        Self::List(v.into())
    }
}
/// Construct a template object from named values.
pub fn record<const N: usize>(pairs: [(&str, Value); N]) -> Value {
    Value::Object(Rc::new(
        pairs.into_iter().map(|(k, v)| (k.into(), v)).collect(),
    ))
}
impl Value {
    /// Mutate the fields of an object, preserving other owners' views.
    pub fn fields_mut(&mut self) -> Option<&mut BTreeMap<String, Value>> {
        match self {
            Self::Object(fields) => Some(Rc::make_mut(fields)),
            _ => None,
        }
    }
    /// Look up a dotted field path, returning the empty value for a missing field.
    pub fn field(&self, key: &str) -> &Self {
        let mut val = self;
        for k in key.split('.') {
            val = match val {
                Self::Object(o) => o.get(k).unwrap_or(&Value::Empty),
                _ => &Value::Empty,
            }
        }
        val
    }
    pub(super) fn truth(&self) -> bool {
        match self {
            Self::Empty => false,
            Self::Text(s) => !s.is_empty(),
            Self::List(v) => !v.is_empty(),
            Self::Number(n) => *n != 0,
            _ => true,
        }
    }
}
