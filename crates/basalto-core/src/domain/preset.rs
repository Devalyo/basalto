use std::collections::{BTreeMap, HashSet};

use serde::{Deserialize, Serialize};

use super::{require_name, PresetId, ShaderId, Validate};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub id: PresetId,
    pub name: String,
    #[serde(default)]
    pub effects: Vec<PresetEffect>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetEffect {
    pub shader_id: ShaderId,
    pub enabled: bool,
    #[serde(default)]
    pub parameters: BTreeMap<String, ParameterValue>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ParameterValue {
    Number(f64),
    Boolean(bool),
    Text(String),
}

impl Validate for Preset {
    fn validate(&self) -> Result<(), String> {
        require_name(&self.name, "preset name")?;
        let mut seen = HashSet::new();
        for effect in &self.effects {
            if !seen.insert(effect.shader_id) {
                return Err(format!(
                    "shader {} appears more than once in preset {}",
                    effect.shader_id, self.name
                ));
            }
            for (key, value) in &effect.parameters {
                require_name(key, "parameter name")?;
                if let ParameterValue::Number(number) = value {
                    if !number.is_finite() {
                        return Err(format!("parameter {key} must be a finite number"));
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{effect, preset};

    #[test]
    fn rejects_a_shader_listed_twice() {
        let (first, second) = (ShaderId::new(), ShaderId::new());
        let mut preset = preset([first, second]);
        assert_eq!(preset.validate(), Ok(()));

        // Disabled and with a setting of its own, it is still the same shader.
        preset.effects.push(PresetEffect {
            enabled: false,
            parameters: BTreeMap::from([("strength".into(), ParameterValue::Number(0.5))]),
            ..effect(first)
        });

        let error = preset.validate().unwrap_err();
        assert!(error.contains("appears more than once"), "{error}");
        assert!(error.contains(&first.to_string()), "{error}");
    }

    #[test]
    fn rejects_non_finite_parameter_values() {
        let mut preset = preset([ShaderId::new()]);
        preset.effects[0].parameters =
            BTreeMap::from([("strength".into(), ParameterValue::Number(f64::NAN))]);

        assert!(preset.validate().unwrap_err().contains("finite"));
    }
}
