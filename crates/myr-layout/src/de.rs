use super::{Error, Options, Value};
use serde::de::{self, DeserializeSeed, IntoDeserializer, MapAccess, SeqAccess, Visitor};
use std::{collections::btree_map, fmt, slice};

#[derive(Debug)]
pub struct DecodeError {
    message: String,
    source: Option<super::Source>,
}
impl de::Error for DecodeError {
    fn custom<T: fmt::Display>(message: T) -> Self {
        Self {
            message: message.to_string(),
            source: None,
        }
    }
}
impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for DecodeError {}
impl DecodeError {
    fn at(mut self, node: &Options) -> Self {
        if self.source.is_none() {
            self.source = Some(node.source.clone());
        }
        self
    }
    pub(super) fn located(self, node: &Options) -> Error {
        Error::new(self.source.as_ref().unwrap_or(&node.source), self.message)
    }
}
impl<'de> de::Deserializer<'de> for &'de Options {
    type Error = DecodeError;
    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        let result = match &self.value {
            Value::Null => visitor.visit_unit(),
            Value::Bool(value) => visitor.visit_bool(*value),
            Value::String(value) => visitor.visit_borrowed_str(value),
            Value::Number(raw) => {
                if let Ok(value) = json5::from_str::<u64>(raw) {
                    visitor.visit_u64(value)
                } else if let Ok(value) = json5::from_str::<i64>(raw) {
                    visitor.visit_i64(value)
                } else {
                    let value = json5::from_str::<f64>(raw)
                        .map_err(|e| <DecodeError as de::Error>::custom(e).at(self))?;
                    visitor.visit_f64(value)
                }
            }
            Value::Array(values) => visitor.visit_seq(Sequence(values.iter())),
            Value::Object(fields) => visitor.visit_map(Mapping {
                entries: fields.iter(),
                value: None,
            }),
        };
        result.map_err(|e: DecodeError| e.at(self))
    }
    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        if matches!(self.value, Value::Null) {
            visitor.visit_none()
        } else {
            visitor.visit_some(self)
        }
        .map_err(|e: DecodeError| e.at(self))
    }
    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        visitor
            .visit_newtype_struct(self)
            .map_err(|e: DecodeError| e.at(self))
    }
    fn deserialize_enum<V: Visitor<'de>>(
        self,
        name: &'static str,
        variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        match &self.value {
            Value::String(value) => visitor.visit_enum(value.as_str().into_deserializer()),
            Value::Object(fields) => de::value::MapAccessDeserializer::new(Mapping {
                entries: fields.iter(),
                value: None,
            })
            .deserialize_enum(name, variants, visitor),
            _ => Err(<DecodeError as de::Error>::custom(
                "Expected a string or tagged object",
            )),
        }
        .map_err(|e: DecodeError| e.at(self))
    }
    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        visitor.visit_unit()
    }
    serde::forward_to_deserialize_any! { bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes byte_buf unit unit_struct seq tuple tuple_struct map struct identifier }
}
struct Sequence<'a>(slice::Iter<'a, Options>);
impl<'de> SeqAccess<'de> for Sequence<'de> {
    type Error = DecodeError;
    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, DecodeError> {
        self.0
            .next()
            .map(|value| seed.deserialize(value).map_err(|e| e.at(value)))
            .transpose()
    }
}
struct Mapping<'a> {
    entries: btree_map::Iter<'a, String, Options>,
    value: Option<&'a Options>,
}
impl<'de> MapAccess<'de> for Mapping<'de> {
    type Error = DecodeError;
    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, DecodeError> {
        let Some((key, value)) = self.entries.next() else {
            return Ok(None);
        };
        self.value = Some(value);
        seed.deserialize(key.as_str().into_deserializer())
            .map(Some)
            .map_err(|e: DecodeError| e.at(value))
    }
    fn next_value_seed<V: DeserializeSeed<'de>>(
        &mut self,
        seed: V,
    ) -> Result<V::Value, DecodeError> {
        let value = self
            .value
            .take()
            .ok_or_else(|| <DecodeError as de::Error>::custom("Missing map value"))?;
        seed.deserialize(value).map_err(|e| e.at(value))
    }
}
