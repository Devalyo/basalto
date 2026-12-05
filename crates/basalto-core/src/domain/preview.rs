use super::{BackendId, PresetId};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PreviewScene {
    Cube,
    Texture,
    Shading,
    Desktop,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "camelCase")]
pub enum PreviewPreset {
    Starter(String),
    Saved(PresetId),
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PreviewPresentation {
    NativeWindow,
    #[default]
    Captured,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PreviewRequest {
    #[serde(default)]
    pub presentation: PreviewPresentation,
    pub scene: PreviewScene,
    pub preset: PreviewPreset,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewSceneInfo {
    pub id: PreviewScene,
    pub name: String,
    pub description: String,
    pub tool: String,
    pub program: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewReadiness {
    pub window_missing: Vec<String>,
    pub scenes: Vec<PreviewSceneInfo>,
    pub missing: Vec<String>,
    pub backend_id: BackendId,
    pub backend_description: String,
    pub included_tool: Option<PreviewToolInfo>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewToolInfo {
    pub revision: String,
    pub directory: PathBuf,
    pub notices: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PreviewPhase {
    Preparing,
    Baseline,
    Applied,
    Live,
    Complete,
    Cancelled,
    Failed,
}
impl PreviewPhase {
    pub fn is_active(self) -> bool {
        matches!(
            self,
            Self::Preparing | Self::Baseline | Self::Applied | Self::Live
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PreviewImage {
    Baseline,
    Applied,
}
impl PreviewImage {
    pub fn file_name(self) -> &'static str {
        match self {
            Self::Baseline => "baseline.png",
            Self::Applied => "applied.png",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewStatus {
    pub presentation: PreviewPresentation,
    pub id: uuid::Uuid,
    pub phase: PreviewPhase,
    pub scene: PreviewScene,
    pub preset_name: String,
    pub backend_id: BackendId,
    pub evidence_directory: PathBuf,
    pub message: String,
    pub baseline_ready: bool,
    pub applied_ready: bool,
    pub baseline_frame: u64,
    pub applied_frame: u64,
    pub diagnostics: String,
}

#[derive(Debug, Clone, Copy)]
pub struct PreviewProgress {
    pub phase: PreviewPhase,
    pub baseline_frame: u64,
    pub applied_frame: u64,
}
