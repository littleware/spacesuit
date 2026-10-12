//! Strict frames on the private namespace-engine channel. Reject ambiguity and
//! resource overflow before any target lookup or kernel effect.
use serde::{
    Serialize,
    de::{self, DeserializeOwned, DeserializeSeed, MapAccess, SeqAccess, Visitor},
};
use serde_json::{Map, Number, Value};
use std::{
    fmt,
    io::{self, Read, Write},
};

pub const MAX_ENGINE_FRAME_BYTES: usize = 1024 * 1024;
pub const MAX_ENGINE_JSON_DEPTH: usize = 32;

pub fn read_engine_frame<T: DeserializeOwned>(mut reader: impl Read) -> io::Result<T> {
    let mut length = [0; 4];
    reader.read_exact(&mut length)?;
    let length = u32::from_be_bytes(length) as usize;
    if !(1..=MAX_ENGINE_FRAME_BYTES).contains(&length) {
        return Err(invalid());
    }
    let mut bytes = vec![0; length];
    reader.read_exact(&mut bytes)?;
    let mut deserializer = serde_json::Deserializer::from_slice(&bytes);
    let value = StrictValue(0)
        .deserialize(&mut deserializer)
        .map_err(|_| invalid())?;
    deserializer.end().map_err(|_| invalid())?;
    serde_json::from_value(value).map_err(|_| invalid())
}

pub fn write_engine_frame(writer: impl Write, value: &impl Serialize) -> io::Result<()> {
    spacesuit_core::runtime_control::write_runtime_controller_frame(writer, value)
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "engine frame is invalid or exceeds its bound",
    )
}

struct StrictValue(usize);

impl<'de> DeserializeSeed<'de> for StrictValue {
    type Value = Value;
    fn deserialize<D: de::Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for StrictValue {
    type Value = Value;
    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("JSON without duplicate keys and within the engine depth bound")
    }
    fn visit_bool<E: de::Error>(self, value: bool) -> Result<Value, E> {
        Ok(Value::Bool(value))
    }
    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Value, E> {
        Ok(Value::Number(value.into()))
    }
    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Value, E> {
        Ok(Value::Number(value.into()))
    }
    fn visit_f64<E: de::Error>(self, value: f64) -> Result<Value, E> {
        Number::from_f64(value)
            .map(Value::Number)
            .ok_or_else(|| E::custom("invalid number"))
    }
    fn visit_str<E: de::Error>(self, value: &str) -> Result<Value, E> {
        Ok(Value::String(value.into()))
    }
    fn visit_string<E: de::Error>(self, value: String) -> Result<Value, E> {
        Ok(Value::String(value))
    }
    fn visit_unit<E: de::Error>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<Value, A::Error> {
        if self.0 >= MAX_ENGINE_JSON_DEPTH {
            return Err(de::Error::custom("depth exceeded"));
        }
        let mut values = Vec::new();
        while let Some(value) = sequence.next_element_seed(StrictValue(self.0 + 1))? {
            values.push(value);
        }
        Ok(Value::Array(values))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        if self.0 >= MAX_ENGINE_JSON_DEPTH {
            return Err(de::Error::custom("depth exceeded"));
        }
        let mut values = Map::new();
        while let Some(key) = map.next_key::<String>()? {
            if values.contains_key(&key) {
                return Err(de::Error::custom("duplicate key"));
            }
            values.insert(key, map.next_value_seed(StrictValue(self.0 + 1))?);
        }
        Ok(Value::Object(values))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn frame(json: &str) -> Vec<u8> {
        let mut bytes = Vec::from((json.len() as u32).to_be_bytes());
        bytes.extend_from_slice(json.as_bytes());
        bytes
    }
    #[test]
    fn parser_rejects_ambiguous_trailing_and_out_of_bounds_input() {
        for json in [
            r#"{"a":1,"a":2}"#,
            r#"{"nested":{"key":1,"key":2}}"#,
            "{} {}",
        ] {
            assert!(read_engine_frame::<Value>(&frame(json)[..]).is_err());
        }
        for depth in [
            MAX_ENGINE_JSON_DEPTH - 1,
            MAX_ENGINE_JSON_DEPTH,
            MAX_ENGINE_JSON_DEPTH + 1,
        ] {
            let json = format!("{}0{}", "[".repeat(depth), "]".repeat(depth));
            assert_eq!(
                read_engine_frame::<Value>(&frame(&json)[..]).is_ok(),
                depth <= MAX_ENGINE_JSON_DEPTH
            );
        }
        for length in [0, MAX_ENGINE_FRAME_BYTES + 1] {
            assert!(read_engine_frame::<Value>(&(length as u32).to_be_bytes()[..]).is_err());
        }
        let json = format!("\"{}\"", "a".repeat(MAX_ENGINE_FRAME_BYTES - 2));
        assert!(read_engine_frame::<Value>(&frame(&json)[..]).is_ok());
        assert!(read_engine_frame::<Value>(&[0, 0, 0, 2, b'{'][..]).is_err());
    }
}
