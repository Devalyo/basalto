use std::fmt;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

macro_rules! entity_id {
    ($name:ident) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub Uuid);

        impl $name {
            pub fn new() -> Self {
                Self(Uuid::new_v4())
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(formatter)
            }
        }
    };
}

entity_id!(GameId);
entity_id!(ShaderId);
entity_id!(PresetId);

/// Serialized as a plain string. Deserialization goes through `TryFrom`, so an
/// invalid id is rejected wherever it enters: IPC requests, the catalog file
/// or packaged metadata. A constructed `BackendId` is therefore always valid.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct BackendId(String);

impl BackendId {
    pub fn new(value: impl Into<String>) -> Result<Self, String> {
        Self::try_from(value.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for BackendId {
    type Error = String;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        validate_backend_id(&value)?;
        Ok(Self(value))
    }
}

impl From<BackendId> for String {
    fn from(id: BackendId) -> Self {
        id.0
    }
}

fn validate_backend_id(value: &str) -> Result<(), String> {
    let valid = !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    if valid {
        Ok(())
    } else {
        Err("backend id must contain only lowercase ASCII letters, digits, and hyphens".into())
    }
}

impl fmt::Display for BackendId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::BackendPreference;

    #[test]
    fn backend_id_json_is_a_plain_string_validated_on_deserialization() {
        let id = BackendId::new("example-backend-2").unwrap();
        assert_eq!(
            serde_json::to_string(&id).unwrap(),
            r#""example-backend-2""#
        );
        assert_eq!(
            serde_json::from_str::<BackendId>(r#""example-backend-2""#).unwrap(),
            id
        );
        for invalid in [r#""Not Valid""#, r#""""#, r#""vk/basalt""#] {
            let error = serde_json::from_str::<BackendId>(invalid).unwrap_err();
            assert!(error.to_string().contains("backend id"), "{error}");
        }
        assert_eq!(
            serde_json::to_value(BackendPreference::Specific(
                BackendId::new("vkbasalt").unwrap()
            ))
            .unwrap(),
            serde_json::json!({ "kind": "specific", "backendId": "vkbasalt" })
        );
        assert_eq!(
            serde_json::to_value(BackendPreference::Automatic).unwrap(),
            serde_json::json!({ "kind": "automatic" })
        );
    }
}
