export type Id = string;

export interface Catalog {
  schemaVersion: number;
  games: Game[];
  shaders: Shader[];
  presets: Preset[];
  /** Left out of library lists and effect pickers; presets using them still work. */
  hiddenShaderIds: Id[];
}

/** A library with nothing in it: the state before the first load, and all that browser mode has. */
export const EMPTY_CATALOG: Catalog = { schemaVersion: 1, games: [], shaders: [], presets: [], hiddenShaderIds: [] };

export interface Game {
  id: Id;
  name: string;
  launchTarget: {
    kind: "command";
    program: string;
    arguments: string[];
    workingDirectory: string | null;
  };
  executionEnvironment:
    | { kind: "native" }
    | { kind: "unknown" }
    | { kind: "compatibilityLayer"; runtime: string; prefix: string | null };
  graphicsApi: "vulkan" | "openGl" | "direct3d" | "unknown";
  backendPreference:
    | { kind: "automatic" }
    | { kind: "specific"; backendId: string };
  assignedPresetId: Id | null;
}

export interface Shader {
  id: Id;
  name: string;
  sourcePath: string;
  format: "reshadeFx" | "glslFragment" | "lutCube" | "lutPng";
  includePaths: string[];
  texturePaths: string[];
  requirements: {
    externalTextures: boolean;
    depthBuffer: boolean;
    runtimeParameters: boolean;
  };
}

export interface ImportShaderRequest {
  name: string;
  sourcePath: string;
  format: Shader["format"];
  includePaths: string[];
  texturePaths: string[];
  requirements: Shader["requirements"];
}

export interface Preset {
  id: Id;
  name: string;
  effects: PresetEffect[];
}

export interface PresetEffect {
  shaderId: Id;
  enabled: boolean;
  parameters: Record<string, number | boolean | string>;
}

export interface BackendDescriptor {
  id: string;
  name: string;
  role: "primary" | "experimental";
  detectedPath: string | null;
  /** Saved changes reach a game that is already running. */
  liveUpdates: boolean;
  /** The overlay this backend shows inside a running game, and the key that opens it. */
  inGameOverlay: { toggleKey: string } | null;
  /** Basalto includes a build of this backend that it installs and can enable or disable. */
  managedBuild: boolean;
  capabilities: {
    shaderFormats: Shader["format"][];
    maxEffects: number | null;
    externalTextures: boolean;
    depthBuffer: boolean;
    runtimeParameters: boolean;
    effectOrdering: boolean;
    curatedParameters: boolean;
  };
  availability:
    | { status: "available" }
    | { status: "unavailable"; reason: string };
}

export interface CompatibilityResult {
  level: "supported" | "partial" | "unsupported";
  renderingEvidence: Array<{
    shaderId: Id;
    sourceSha256: string | null;
    references: Array<{ backendId: string; backendRevision: string; environment: string; coverage: string; evidence: string }>;
  }>;
  issues: Array<{
    code: CompatibilityIssueCode;
    severity: "warning" | "error";
    message: string;
  }>;
}

/** What a compatibility issue is about; the core's `CompatibilityIssueCode`. */
export type CompatibilityIssueCode =
  | "shader_format_unsupported"
  | "external_textures_unsupported"
  | "depth_buffer_unsupported"
  | "runtime_parameters_unsupported"
  | "shader_parameters_invalid"
  | "shader_content_modified"
  | "effect_ordering_unsupported"
  | "effect_count_unsupported"
  | "execution_environment_unsupported"
  | "launch_program_missing"
  | "working_directory_missing"
  | "shader_missing"
  | "shader_source_missing"
  | "include_path_missing"
  | "texture_path_missing"
  | "no_enabled_effects"
  | "multiple_luts_unsupported"
  | "includes_unsupported"
  | "backend_configuration_unsupported";

export interface PreparedExecution {
  backendId: string;
  program: string;
  arguments: string[];
  workingDirectory: string | null;
  environment: Record<string, string>;
  generatedFiles: Array<{ path: string; contents: string }>;
  fileCopies: Array<{ source: string; destination: string; lifetime: CopyLifetime }>;
}

/** `untilExit` copies are removed once the launched game exits. */
export type CopyLifetime = "persistent" | "untilExit";

export interface PreparationResult {
  compatibility: CompatibilityResult;
  execution: PreparedExecution;
}

export interface InGameChanges {
  preset: Preset;
  summary: string[];
}
export interface LiveUpdateResult {
  games: string[];
  skipped: Array<{ game: string; reason: string }>;
}
export interface ApplyResult {
  backendId: string;
  processId: number;
  stdoutLogPath: string;
  stderrLogPath: string;
  compatibility: CompatibilityResult;
}
/** What the core knows about a launched game; `unknown` after a Basalto restart. */
export type LaunchStatus =
  | { kind: "running" }
  | { kind: "exited"; elapsedMs: number; code: number | null; signal: number | null }
  | { kind: "unknown" };
export interface ManagedBackendStatus {
  version: string;
  revision: string;
  platform: string;
  payloadSha256: string;
  payloadBytes: number;
  destination: string;
  enabled: boolean;
  canEnable: boolean;
  updateAvailable: boolean;
  integrity: ManagedBackendIntegrity;
  message: string;
  notices: string;
}

/**
 * State of the included build's files: `bundled` (included, not enabled),
 * `verified` (enabled, every file matches), `needsAttention` (files changed or
 * missing) or `unsupported` (the build does not run on this platform).
 */
export type ManagedBackendIntegrity = "needsAttention" | "unsupported" | "verified" | "bundled";

/** How a failed command arrives over IPC: a plain object, not an Error. `messageOf` reads it. */
export interface AppErrorDto {
  code:
    | "validation"
    | "conflict"
    | "game_not_found"
    | "shader_not_found"
    | "preset_not_found"
    | "backend_not_found"
    | "backend_unavailable"
    | "no_compatible_backend"
    | "incompatible"
    | "persistence"
    | "backend"
    | "partial_confirmation_required"
    | "in_game_changes_pending"
    | "execution";
  message: string;
}
