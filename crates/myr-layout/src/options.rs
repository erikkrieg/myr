use super::{Error, Layer, Setting, Source};
use std::collections::BTreeMap;

/// The JSON5 content of a setting. Each nested `Options` value carries its own origin.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Value {
    /// An explicit `null` that can override an inherited value.
    Null,
    /// A JSON5 `true` or `false` literal.
    Bool(bool),
    /// A number in its original JSON5 spelling, such as `0x2A` or `Infinity`.
    Number(String),
    /// Decoded text with quotes removed and escapes resolved.
    String(String),
    /// Items in their declared order, each with its own source span.
    Array(Vec<Options>),
    /// Members indexed by decoded key and iterated in key order.
    Object(BTreeMap<String, Options>),
}

/// A JSON5 value with provenance at every object member and array item.
///
/// Enable `myr-layout/serde` to use `Options::decode`. `myr-language` enables it automatically.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Options {
    /// The setting's JSON5 content.
    pub value: Value,
    /// Location to report if this value fails validation.
    pub source: Source,
    /// Layer that supplied this value. Members of a merged object can have different layers.
    pub layer: Layer,
}
impl Default for Options {
    fn default() -> Self {
        Self::object([] as [(&str, Options); 0])
    }
}
impl Options {
    /// Wraps `value` with the source label `Rust settings` and `Layer::Framework`.
    pub fn new(value: Value) -> Self {
        Self {
            value,
            source: Source::rust("Rust settings"),
            layer: Layer::Framework,
        }
    }
    /// Collects entries into an object, preserving each value's source and layer.
    /// If a key repeats, the last value wins.
    pub fn object(entries: impl IntoIterator<Item = (impl Into<String>, Options)>) -> Self {
        Self::new(Value::Object(
            entries.into_iter().map(|(k, v)| (k.into(), v)).collect(),
        ))
    }
    /// Collects items in iteration order, preserving each item's source and layer.
    pub fn array(values: impl IntoIterator<Item = Options>) -> Self {
        Self::new(Value::Array(values.into_iter().collect()))
    }
    /// Returns this node with a new source. Child locations stay intact.
    pub fn at(mut self, source: Source) -> Self {
        self.source = source;
        self
    }
    /// Borrows the members in key order or returns an error if this value is not an object.
    pub fn fields(&self) -> Result<&BTreeMap<String, Self>, Error> {
        match &self.value {
            Value::Object(fields) => Ok(fields),
            _ => Err(self.error("Expected an options object")),
        }
    }
    /// Borrows the member named `name`. Reports a missing key or a non-object at this
    /// node's source.
    pub fn get(&self, name: &str) -> Result<&Self, Error> {
        self.fields()?
            .get(name)
            .ok_or_else(|| self.error(format!("Missing setting {name:?}")))
    }
    /// Follows object keys in order, returning an error at the first failed lookup.
    /// An empty path returns `self`.
    pub fn path(&self, path: &[&str]) -> Result<&Self, Error> {
        path.iter().try_fold(self, |node, key| node.get(key))
    }
    /// Borrows a member if present, including explicit `null`. Missing keys and non-objects
    /// return `None`.
    pub fn optional(&self, name: &str) -> Option<&Self> {
        self.fields().ok()?.get(name)
    }
    /// Creates a validation error pointing to this value's source.
    pub fn error(&self, message: impl Into<String>) -> Error {
        Error::new(&self.source, message)
    }
    /// Requires an object with no keys outside `names`. All listed keys are optional.
    /// An unsupported key produces an error at its value.
    pub fn only(&self, names: &[&str]) -> Result<(), Error> {
        for (key, value) in self.fields()? {
            if !names.contains(&key.as_str()) {
                return Err(value.error(format!("Unsupported widget setting {key:?}")));
            }
        }
        Ok(())
    }
    /// Reads a boolean with its source and layer. Any other type returns an error.
    pub fn boolean(&self) -> Result<Setting<bool>, Error> {
        match self.value {
            Value::Bool(value) => Ok(self.setting(value)),
            _ => Err(self.error("Expected true or false")),
        }
    }
    /// Copies a string with its source and layer. Any other type returns an error.
    pub fn string(&self) -> Result<Setting<String>, Error> {
        match &self.value {
            Value::String(value) => Ok(self.setting(value.clone())),
            _ => Err(self.error("Expected a string")),
        }
    }
    /// Copies an array of strings into a setting with the array's source and layer.
    /// Rejects non-arrays and reports the first non-string item at its own source.
    pub fn strings(&self) -> Result<Setting<Vec<String>>, Error> {
        let Value::Array(values) = &self.value else {
            return Err(self.error("Expected an array"));
        };
        Ok(self.setting(
            values
                .iter()
                .map(|v| v.string().map(|s| s.value))
                .collect::<Result<_, _>>()?,
        ))
    }
    /// Looks up this string in `choices` and copies the value of the first exact match.
    /// Returns an error at this setting for a non-string or an unknown name.
    pub fn choice<T: Copy>(&self, choices: &[(&str, T)]) -> Result<Setting<T>, Error> {
        let text = self.string()?;
        choices
            .iter()
            .find(|(name, _)| *name == text.value)
            .map(|(_, value)| self.setting(*value))
            .ok_or_else(|| {
                self.error(format!(
                    "Expected one of: {}",
                    choices
                        .iter()
                        .map(|(name, _)| *name)
                        .collect::<Vec<_>>()
                        .join(", ")
                ))
            })
    }
    fn setting<T>(&self, value: T) -> Setting<T> {
        Setting {
            value,
            layer: self.layer,
            source: self.source.clone(),
        }
    }
    /// Applies `patch` in place. Later calls take precedence. New and replaced values
    /// keep their source spans from `patch` and take the supplied `layer`.
    ///
    /// Two objects merge recursively by key. A nonempty patch also updates the merged
    /// object's source and layer. Untouched members keep their origins.
    ///
    /// If either value is a scalar, an array or `null`, the patch replaces the whole value.
    pub fn overlay(&mut self, patch: &Self, layer: Layer) {
        if let (Value::Object(target), Value::Object(incoming)) = (&mut self.value, &patch.value) {
            for (key, value) in incoming {
                if let Some(target) = target.get_mut(key) {
                    target.overlay(value, layer);
                } else {
                    let mut value = value.clone();
                    value.set_layer(layer);
                    target.insert(key.clone(), value);
                }
            }
            if !incoming.is_empty() {
                self.source = patch.source.clone();
                self.layer = layer;
            }
        } else {
            *self = patch.clone();
            self.set_layer(layer);
        }
    }
    /// Assigns `layer` to this value and all descendants, preserving their source spans.
    pub fn set_layer(&mut self, layer: Layer) {
        self.layer = layer;
        match &mut self.value {
            Value::Object(fields) => fields.values_mut().for_each(|v| v.set_layer(layer)),
            Value::Array(values) => values.iter_mut().for_each(|v| v.set_layer(layer)),
            _ => {}
        }
    }
    /// Returns compact JSON5 in key order, omitting source and layer information.
    /// Number spellings are emitted verbatim.
    pub fn to_json5(&self) -> String {
        match &self.value {
            Value::Null => "null".into(),
            Value::Bool(value) => value.to_string(),
            Value::Number(value) => value.clone(),
            Value::String(value) => quoted(value),
            Value::Array(values) => format!(
                "[{}]",
                values
                    .iter()
                    .map(Self::to_json5)
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Value::Object(fields) => format!(
                "{{{}}}",
                fields
                    .iter()
                    .map(|(k, v)| format!("{}:{}", quoted(k), v.to_json5()))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
        }
    }
    /// Deserializes these settings into an owned `T` using Serde. Errors point to the
    /// most specific source available, including nested members and array items.
    ///
    /// Requires the `myr-layout/serde` feature.
    #[cfg(feature = "serde")]
    pub fn decode<T: serde::de::DeserializeOwned>(&self) -> Result<T, Error> {
        T::deserialize(self).map_err(|e| e.located(self))
    }
}
fn quoted(value: &str) -> String {
    let mut result = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' => result.push_str("\\\""),
            '\\' => result.push_str("\\\\"),
            c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => {
                result.push_str(&format!("\\u{:04x}", c as u32))
            }
            c => result.push(c),
        }
    }
    result.push('"');
    result
}
impl From<bool> for Options {
    fn from(value: bool) -> Self {
        Self::new(Value::Bool(value))
    }
}
impl From<String> for Options {
    fn from(value: String) -> Self {
        Self::new(Value::String(value))
    }
}
impl From<&str> for Options {
    fn from(value: &str) -> Self {
        value.to_owned().into()
    }
}
impl From<Vec<String>> for Options {
    fn from(value: Vec<String>) -> Self {
        Self::array(value.into_iter().map(Self::from))
    }
}
