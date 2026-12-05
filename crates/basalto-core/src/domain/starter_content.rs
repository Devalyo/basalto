use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{BackendId, ParameterValue, Preset, PresetEffect, PresetId, Shader, ShaderId};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StarterPack {
    pub id: String,
    pub revision: u32,
    pub description: String,
    pub license_status: String,
    pub effects: Vec<StarterEffect>,
    pub presets: Vec<StarterPreset>,
}

impl StarterPack {
    /// The included effect with this id, or `None` when `id` is not an included
    /// effect's. By id only: it says nothing about the file a shader with that
    /// id points to. Whoever is about to trust the reviewed controls for a file
    /// on disk uses the stricter lookup that also compares the file's bytes
    /// (`infrastructure::verified_starter_effect`).
    pub fn effect(&self, id: ShaderId) -> Option<&StarterEffect> {
        self.effects.iter().find(|effect| effect.id == id)
    }

    /// A new preset made from the included template `template_id`: the
    /// template's name and its effects in order, all enabled, with no
    /// parameter overrides. It has its own identity and is not yet in any
    /// catalog. `Err` names a template the pack does not have.
    pub fn preset_from_template(&self, template_id: &str) -> Result<Preset, String> {
        let template = self
            .presets
            .iter()
            .find(|preset| preset.id == template_id)
            .ok_or_else(|| format!("unknown starter preset {template_id}"))?;
        Ok(Preset {
            id: PresetId::new(),
            name: template.name.clone(),
            effects: template
                .shader_ids
                .iter()
                .map(|shader_id| PresetEffect {
                    shader_id: *shader_id,
                    enabled: true,
                    parameters: BTreeMap::new(),
                })
                .collect(),
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StarterEffect {
    pub id: ShaderId,
    pub name: String,
    pub description: String,
    pub file_name: String,
    pub sha256: String,
    #[serde(default = "first_revision")]
    pub resource_revision: u32,
    #[serde(default)]
    pub parameters: Vec<ScalarParameter>,
    #[serde(default)]
    pub validation: Vec<RenderingReference>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RenderingReference {
    pub backend_id: BackendId,
    pub backend_revision: String,
    pub environment: String,
    pub coverage: String,
    pub evidence: String,
}

fn first_revision() -> u32 {
    1
}

/// Curated scalar controls, not arbitrary FX uniform discovery or live updates.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScalarParameter {
    pub key: String,
    pub label: String,
    pub default: f64,
    pub min: f64,
    pub max: f64,
    pub step: f64,
}

/// The value of a control, given the overrides a preset effect stores for its
/// shader (`PresetEffect::parameters`, by parameter key). `checked` is the
/// validation. The other three rules answer different questions and are kept
/// apart on purpose; each says how it treats a value `checked` refuses.
impl ScalarParameter {
    /// The number a preset may store for this control: finite and within
    /// `min..=max`. Anything else is an error that names the control.
    pub fn checked(&self, value: &ParameterValue) -> Result<f64, String> {
        let ParameterValue::Number(number) = value else {
            return Err(format!("{} must be a number", self.label));
        };
        if !number.is_finite() || *number < self.min || *number > self.max {
            return Err(format!(
                "{} must be between {} and {}",
                self.label, self.min, self.max
            ));
        }
        Ok(*number)
    }

    /// The value to show for this control: the override when `checked` accepts
    /// it, otherwise the default.
    ///
    /// Lenient where `checked` is strict: an override that is missing, not a
    /// number or out of range reads as the default, with no error. It is for
    /// displaying an effect whose overrides nothing has checked (the check
    /// covers the enabled effects of a preset being applied, not the disabled
    /// ones), where a control must still show a usable value.
    pub fn value_or_default(&self, overrides: &BTreeMap<String, ParameterValue>) -> f64 {
        overrides
            .get(&self.key)
            .and_then(|value| self.checked(value).ok())
            .unwrap_or(self.default)
    }

    /// The number stored for this control, exactly as stored, or the default
    /// when none is stored (or what is stored is not a number).
    ///
    /// Not range-checked, unlike `value_or_default`: it is for comparing two
    /// versions of a preset, where a stored number that is out of range is
    /// still what the preset holds, and replacing it is a change to report.
    pub fn stored_or_default(&self, overrides: &BTreeMap<String, ParameterValue>) -> f64 {
        match overrides.get(&self.key) {
            Some(ParameterValue::Number(number)) => *number,
            _ => self.default,
        }
    }

    /// Takes into `overrides` a number this control was set to outside Basalto
    /// (read back from a running game). Three outcomes:
    ///
    /// - `checked` refuses the number: it is ignored and the override stays as
    ///   it was, valid or not;
    /// - the number is the default: the override is removed, because a preset
    ///   stores only what differs from the default;
    /// - any other number: it becomes the override.
    pub fn import(&self, overrides: &mut BTreeMap<String, ParameterValue>, value: f64) {
        let Ok(value) = self.checked(&ParameterValue::Number(value)) else {
            return;
        };
        if value == self.default {
            overrides.remove(&self.key);
        } else {
            overrides.insert(self.key.clone(), ParameterValue::Number(value));
        }
    }
}

impl StarterEffect {
    /// The parameter overrides of `effect` as checked numbers, by parameter key.
    /// The rule: an override must name a reviewed control of an included effect
    /// and hold a number within that control's range.
    ///
    /// `reviewed` is the included-effect metadata of `shader`, or `None` when
    /// `shader` is not an included effect; such a shader has no reviewed
    /// controls, so any override is refused. The caller verifies first that the
    /// shader's source still is the included one; this function reads no file.
    pub fn checked_overrides(
        reviewed: Option<&Self>,
        shader: &Shader,
        effect: &PresetEffect,
    ) -> Result<BTreeMap<String, f64>, String> {
        if effect.parameters.is_empty() {
            return Ok(BTreeMap::new());
        }
        let reviewed = reviewed.ok_or_else(|| format!("{} has no reviewed parameter definitions. Remove its overrides; arbitrary imported uniforms are not supported yet.", shader.name))?;
        effect
            .parameters
            .iter()
            .map(|(key, value)| {
                let control = reviewed
                    .parameters
                    .iter()
                    .find(|parameter| parameter.key == *key)
                    .ok_or_else(|| format!("Unknown parameter {key} for {}", shader.name))?;
                Ok((key.clone(), control.checked(value)?))
            })
            .collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StarterPreset {
    pub id: String,
    pub name: String,
    pub description: String,
    pub shader_ids: Vec<ShaderId>,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An included effect with one reviewed control, "Stops", from -2 to 2.
    fn reviewed_effect(shader: &Shader) -> StarterEffect {
        StarterEffect {
            id: shader.id,
            name: "Exposure".into(),
            description: "fixture".into(),
            file_name: "Exposure.fx".into(),
            sha256: "fixture".into(),
            resource_revision: 1,
            parameters: vec![ScalarParameter {
                key: "Stops".into(),
                label: "Exposure (stops)".into(),
                default: 0.25,
                min: -2.0,
                max: 2.0,
                step: 0.05,
            }],
            validation: vec![],
        }
    }

    #[test]
    fn overrides_must_be_in_range_numbers_of_reviewed_controls() {
        let shader = crate::test_support::shader("/library/Exposure.fx").build();
        let reviewed = reviewed_effect(&shader);
        let effect = |key: &str, value: ParameterValue| PresetEffect {
            shader_id: shader.id,
            enabled: true,
            parameters: BTreeMap::from([(key.into(), value)]),
        };
        let check = |reviewed: Option<&StarterEffect>, effect: &PresetEffect| {
            StarterEffect::checked_overrides(reviewed, &shader, effect)
        };

        for number in [-2.0, 0.25, 2.0] {
            assert_eq!(
                check(
                    Some(&reviewed),
                    &effect("Stops", ParameterValue::Number(number))
                ),
                Ok(BTreeMap::from([("Stops".into(), number)]))
            );
        }
        let refused = [
            (
                "Stops",
                ParameterValue::Number(-2.1),
                "Exposure (stops) must be between -2 and 2",
            ),
            (
                "Stops",
                ParameterValue::Number(f64::NAN),
                "Exposure (stops) must be between -2 and 2",
            ),
            (
                "Stops",
                ParameterValue::Boolean(true),
                "Exposure (stops) must be a number",
            ),
            (
                "Stops",
                ParameterValue::Text("1\ninjected=true".into()),
                "Exposure (stops) must be a number",
            ),
            (
                "unknown",
                ParameterValue::Number(0.5),
                "Unknown parameter unknown for Demo",
            ),
        ];
        for (key, value, message) in refused {
            assert_eq!(
                check(Some(&reviewed), &effect(key, value)),
                Err(message.into())
            );
        }

        // A shader that is not an included effect has no reviewed controls: it
        // takes no override, and needs none to be accepted.
        let imported = check(None, &effect("Stops", ParameterValue::Number(0.25)));
        assert!(imported
            .unwrap_err()
            .starts_with("Demo has no reviewed parameter definitions."));
        let mut defaults = effect("Stops", ParameterValue::Number(0.25));
        defaults.parameters.clear();
        assert_eq!(check(None, &defaults), Ok(BTreeMap::new()));
        assert_eq!(check(Some(&reviewed), &defaults), Ok(BTreeMap::new()));
    }

    /// One row per kind of stored override: what each rule makes of it.
    #[test]
    fn the_rules_for_a_control_s_value_differ_only_where_they_say_so() {
        let shader = crate::test_support::shader("/library/Exposure.fx").build();
        let stops = reviewed_effect(&shader).parameters.remove(0);
        let with = |value: ParameterValue| BTreeMap::from([("Stops".to_owned(), value)]);
        let rows = [
            // (overrides, validation accepts it, value to show, value as stored)
            (BTreeMap::new(), None, 0.25, 0.25),
            (with(ParameterValue::Number(1.5)), Some(true), 1.5, 1.5),
            (with(ParameterValue::Number(-2.0)), Some(true), -2.0, -2.0),
            (with(ParameterValue::Number(7.0)), Some(false), 0.25, 7.0),
            (
                with(ParameterValue::Text("1".into())),
                Some(false),
                0.25,
                0.25,
            ),
            (with(ParameterValue::Boolean(true)), Some(false), 0.25, 0.25),
        ];
        for (overrides, accepted, shown, stored) in rows {
            let checked = overrides
                .get("Stops")
                .map(|value| stops.checked(value).is_ok());
            assert_eq!(checked, accepted, "{overrides:?}");
            assert_eq!(stops.value_or_default(&overrides), shown, "{overrides:?}");
            assert_eq!(stops.stored_or_default(&overrides), stored, "{overrides:?}");
        }
        // Not finite: shown as the default, compared as stored.
        let not_finite = with(ParameterValue::Number(f64::NAN));
        assert_eq!(stops.value_or_default(&not_finite), 0.25);
        assert!(stops.stored_or_default(&not_finite).is_nan());
        // Another control's override is not this control's.
        let other = BTreeMap::from([("Other".to_owned(), ParameterValue::Number(1.0))]);
        assert_eq!(stops.value_or_default(&other), 0.25);
    }

    #[test]
    fn a_number_from_outside_is_ignored_removes_the_override_or_becomes_it() {
        let shader = crate::test_support::shader("/library/Exposure.fx").build();
        let stops = reviewed_effect(&shader).parameters.remove(0);
        let stored = |number: f64| {
            BTreeMap::from([
                ("Stops".to_owned(), ParameterValue::Number(number)),
                ("Other".to_owned(), ParameterValue::Number(9.0)),
            ])
        };
        let import = |mut overrides: BTreeMap<String, ParameterValue>, value: f64| {
            stops.import(&mut overrides, value);
            overrides
        };

        // Refused by the validation: ignored, whatever was stored stays.
        for refused in [2.5, -7.0, f64::NAN, f64::INFINITY] {
            assert_eq!(import(stored(1.0), refused), stored(1.0), "{refused}");
            assert_eq!(import(stored(55.0), refused), stored(55.0), "{refused}");
            assert_eq!(import(BTreeMap::new(), refused), BTreeMap::new());
        }
        // The default: the override goes, and only this control's.
        let mut without = stored(1.0);
        without.remove("Stops");
        assert_eq!(import(stored(1.0), 0.25), without);
        assert_eq!(import(BTreeMap::new(), 0.25), BTreeMap::new());
        // Any other accepted number: it is the override now.
        assert_eq!(import(stored(1.0), -2.0), stored(-2.0));
        assert_eq!(import(without.clone(), 2.0), stored(2.0));
    }

    #[test]
    fn an_included_effect_is_found_by_its_id() {
        let shader = crate::test_support::shader("/library/Exposure.fx").build();
        let pack = StarterPack {
            id: "fixture".into(),
            revision: 1,
            description: "fixture".into(),
            license_status: "fixture".into(),
            effects: vec![reviewed_effect(&shader)],
            presets: vec![],
        };
        assert_eq!(
            pack.effect(shader.id).map(|effect| effect.id),
            Some(shader.id)
        );
        assert!(pack.effect(ShaderId::new()).is_none());
    }

    #[test]
    fn rendering_reference_json_keeps_a_plain_backend_id_string() {
        let json = serde_json::json!({
            "backendId": "vkbasalt",
            "backendRevision": "0.3.2.10",
            "environment": "native",
            "coverage": "fixture",
            "evidence": "docs",
        });
        let reference: RenderingReference = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(reference.backend_id.as_str(), "vkbasalt");
        assert_eq!(serde_json::to_value(&reference).unwrap(), json);
        let mut invalid = json;
        invalid["backendId"] = "VkBasalt".into();
        assert!(serde_json::from_value::<RenderingReference>(invalid).is_err());
    }
}
