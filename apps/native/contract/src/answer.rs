//! Answers that say `ok`, and what cannot be read at all.

use serde::{Deserialize, Deserializer, de::DeserializeOwned, de::Error};
use serde_json::Value;

/// An acknowledgement: `{ ok: true, … }` with what was asked for, or `{ ok: false, … }`.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer<T, R> {
    Yes(T),
    No(R),
}

/// Why the server said no, in its own word.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Refusal<W> {
    pub error: W,
}

/// A yes with nothing beside it, or a no without a reason.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Unsaid {}

impl<'de, T: DeserializeOwned, R: DeserializeOwned> Deserialize<'de> for Answer<T, R> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let answer = Value::deserialize(deserializer)?;
        match answer["ok"].as_bool() {
            Some(true) => serde_json::from_value(answer).map(Self::Yes),
            Some(false) => serde_json::from_value(answer).map(Self::No),
            None => return Err(D::Error::missing_field("ok")),
        }
        .map_err(D::Error::custom)
    }
}

#[cfg(test)]
impl<T: schemars::JsonSchema, R: schemars::JsonSchema> schemars::JsonSchema for Answer<T, R> {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        format!("Answer_of_{}_or_{}", T::schema_name(), R::schema_name()).into()
    }

    fn json_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        let side = |ok: bool, rest: schemars::Schema| {
            schemars::json_schema!({
                "type": "object",
                "properties": { "ok": { "const": ok } },
                "required": ["ok"],
                "allOf": [rest],
            })
        };
        let (yes, no) = (
            generator.subschema_for::<T>(),
            generator.subschema_for::<R>(),
        );
        schemars::json_schema!({ "oneOf": [side(true, yes), side(false, no)] })
    }
}

/// Something arrived in a shape this version does not know. It names what, never what
/// was in it, because this ends up in the log.
#[derive(Clone, Debug, PartialEq)]
pub struct Unreadable(pub &'static str);

impl std::fmt::Display for Unreadable {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "{} arrived in a shape this app does not know",
            self.0
        )
    }
}

impl std::error::Error for Unreadable {}
