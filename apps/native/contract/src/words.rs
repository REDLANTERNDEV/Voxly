//! Unions of words, such as why a member left a voice channel.

/// An enum of the words a union allows, which also keeps a word it does not know.
///
/// A newer server may add a word without raising the contract version. This app then
/// still learns that something happened, and the example check still names the word.
macro_rules! words {
    ($($(#[$note:meta])* pub enum $Name:ident { $($Word:ident = $text:literal),+ $(,)? })+) => {$(
        $(#[$note])*
        #[derive(Clone, Debug, PartialEq, Eq, Hash)]
        pub enum $Name {
            $($Word,)+
            Unknown(String),
        }

        impl $Name {
            pub fn as_str(&self) -> &str {
                match self {
                    $(Self::$Word => $text,)+
                    Self::Unknown(word) => word,
                }
            }
        }

        impl std::fmt::Display for $Name {
            fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str(self.as_str())
            }
        }

        impl serde::Serialize for $Name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }

        impl<'de> serde::Deserialize<'de> for $Name {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let word = String::deserialize(deserializer)?;
                Ok(match word.as_str() {
                    $($text => Self::$Word,)+
                    _ => Self::Unknown(word),
                })
            }
        }

        #[cfg(test)]
        impl schemars::JsonSchema for $Name {
            fn schema_name() -> std::borrow::Cow<'static, str> {
                stringify!($Name).into()
            }

            fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
                schemars::json_schema!({ "type": "string", "enum": [$($text),+] })
            }
        }
    )+};
}
