use super::{Error, Layer, Setting, Source};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Value {
    Null,
    Bool(bool),
    Number(String),
    String(String),
    Array(Vec<Options>),
    Object(BTreeMap<String, Options>),
}

/// A JSON5 value with provenance at every object member and array item.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Options {
    pub value: Value,
    pub source: Source,
    pub layer: Layer,
}
impl Default for Options {
    fn default() -> Self {
        Self::object([] as [(&str, Options); 0])
    }
}
impl Options {
    pub fn new(value: Value) -> Self {
        Self {
            value,
            source: Source::rust("Rust settings"),
            layer: Layer::Framework,
        }
    }
    pub fn object(entries: impl IntoIterator<Item = (impl Into<String>, Options)>) -> Self {
        Self::new(Value::Object(
            entries.into_iter().map(|(k, v)| (k.into(), v)).collect(),
        ))
    }
    pub fn array(values: impl IntoIterator<Item = Options>) -> Self {
        Self::new(Value::Array(values.into_iter().collect()))
    }
    pub fn at(mut self, source: Source) -> Self {
        self.source = source;
        self
    }
    pub fn fields(&self) -> Result<&BTreeMap<String, Self>, Error> {
        match &self.value {
            Value::Object(fields) => Ok(fields),
            _ => Err(self.error("Expected an options object")),
        }
    }
    pub fn get(&self, name: &str) -> Result<&Self, Error> {
        self.fields()?
            .get(name)
            .ok_or_else(|| self.error(format!("Missing setting {name:?}")))
    }
    pub fn path(&self, path: &[&str]) -> Result<&Self, Error> {
        path.iter().try_fold(self, |node, key| node.get(key))
    }
    pub fn optional(&self, name: &str) -> Option<&Self> {
        self.fields().ok()?.get(name)
    }
    pub fn error(&self, message: impl Into<String>) -> Error {
        Error::new(&self.source, message)
    }
    pub fn only(&self, names: &[&str]) -> Result<(), Error> {
        for (key, value) in self.fields()? {
            if !names.contains(&key.as_str()) {
                return Err(value.error(format!("Unsupported widget setting {key:?}")));
            }
        }
        Ok(())
    }
    pub fn boolean(&self) -> Result<Setting<bool>, Error> {
        match self.value {
            Value::Bool(value) => Ok(self.setting(value)),
            _ => Err(self.error("Expected true or false")),
        }
    }
    pub fn string(&self) -> Result<Setting<String>, Error> {
        match &self.value {
            Value::String(value) => Ok(self.setting(value.clone())),
            _ => Err(self.error("Expected a string")),
        }
    }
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
    pub fn set_layer(&mut self, layer: Layer) {
        self.layer = layer;
        match &mut self.value {
            Value::Object(fields) => fields.values_mut().for_each(|v| v.set_layer(layer)),
            Value::Array(values) => values.iter_mut().for_each(|v| v.set_layer(layer)),
            _ => {}
        }
    }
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
