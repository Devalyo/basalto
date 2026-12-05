use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CompatibilityLevel {
    Unsupported,
    Partial,
    Supported,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompatibilityResult {
    pub level: CompatibilityLevel,
    #[serde(default)]
    pub issues: Vec<CompatibilityIssue>,
    /// Historical controlled runs, not proof of this game's rendering.
    #[serde(default)]
    pub rendering_evidence: Vec<ShaderRenderingEvidence>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShaderRenderingEvidence {
    pub shader_id: super::ShaderId,
    pub source_sha256: Option<String>,
    pub references: Vec<super::RenderingReference>,
}

impl CompatibilityResult {
    pub fn from_issues(issues: Vec<CompatibilityIssue>) -> Self {
        Self {
            level: level_of(&issues),
            issues,
            rendering_evidence: Vec::new(),
        }
    }

    /// Appends an issue and recomputes the level, so the level can never
    /// disagree with the issues it summarizes.
    pub fn push_issue(&mut self, issue: CompatibilityIssue) {
        self.issues.push(issue);
        self.level = level_of(&self.issues);
    }
}

fn level_of(issues: &[CompatibilityIssue]) -> CompatibilityLevel {
    if issues
        .iter()
        .any(|issue| issue.severity == CompatibilitySeverity::Error)
    {
        CompatibilityLevel::Unsupported
    } else if issues.is_empty() {
        CompatibilityLevel::Supported
    } else {
        CompatibilityLevel::Partial
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompatibilityIssue {
    pub code: CompatibilityIssueCode,
    pub severity: CompatibilitySeverity,
    pub message: String,
}

impl CompatibilityIssue {
    /// A blocking issue: the result that contains it is `Unsupported`.
    pub fn error(code: CompatibilityIssueCode, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: CompatibilitySeverity::Error,
            message: message.into(),
        }
    }

    /// A non-blocking issue: alone, it makes the result `Partial`, which the
    /// user must accept before a launch.
    pub fn warning(code: CompatibilityIssueCode, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: CompatibilitySeverity::Warning,
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompatibilityIssueCode {
    ShaderFormatUnsupported,
    ExternalTexturesUnsupported,
    DepthBufferUnsupported,
    RuntimeParametersUnsupported,
    ShaderParametersInvalid,
    ShaderContentModified,
    EffectOrderingUnsupported,
    EffectCountUnsupported,
    ExecutionEnvironmentUnsupported,
    LaunchProgramMissing,
    WorkingDirectoryMissing,
    ShaderMissing,
    ShaderSourceMissing,
    IncludePathMissing,
    TexturePathMissing,
    NoEnabledEffects,
    MultipleLutsUnsupported,
    IncludesUnsupported,
    BackendConfigurationUnsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CompatibilitySeverity {
    Warning,
    Error,
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: CompatibilityIssueCode = CompatibilityIssueCode::ExecutionEnvironmentUnsupported;

    #[test]
    fn constructors_set_the_severity_their_name_states() {
        let error = CompatibilityIssue::error(CODE, "fixture");
        let warning = CompatibilityIssue::warning(CODE, String::from("fixture"));
        assert_eq!(error.severity, CompatibilitySeverity::Error);
        assert_eq!(warning.severity, CompatibilitySeverity::Warning);
        assert_eq!((error.code, error.message.as_str()), (CODE, "fixture"));
        assert_eq!((warning.code, warning.message.as_str()), (CODE, "fixture"));
    }

    #[test]
    fn pushing_issues_recomputes_the_level_and_keeps_evidence() {
        let mut result = CompatibilityResult::from_issues(vec![]);
        result.rendering_evidence.push(ShaderRenderingEvidence {
            shader_id: crate::domain::ShaderId::new(),
            source_sha256: None,
            references: vec![],
        });
        assert_eq!(result.level, CompatibilityLevel::Supported);
        result.push_issue(CompatibilityIssue::warning(CODE, "fixture"));
        assert_eq!(result.level, CompatibilityLevel::Partial);
        result.push_issue(CompatibilityIssue::error(CODE, "fixture"));
        assert_eq!(result.level, CompatibilityLevel::Unsupported);
        result.push_issue(CompatibilityIssue::warning(CODE, "fixture"));
        assert_eq!(result.level, CompatibilityLevel::Unsupported);
        assert_eq!(result.rendering_evidence.len(), 1);
    }
}
