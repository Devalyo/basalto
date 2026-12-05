/** Shared test data. Builders return fresh objects; pass overrides for the fields a test cares about. */
import type {
  BackendDescriptor,
  Catalog,
  CompatibilityResult,
  Game,
  PreparationResult,
  Preset,
  Shader,
} from "../types/domain";
import type { PreviewReadiness, PreviewStatus } from "../types/preview";

export function game(overrides: Partial<Game> = {}): Game {
  return {
    id: "game",
    name: "Game",
    launchTarget: { kind: "command", program: "/bin/true", arguments: [], workingDirectory: null },
    executionEnvironment: { kind: "native" },
    graphicsApi: "vulkan",
    backendPreference: { kind: "automatic" },
    assignedPresetId: "preset",
    ...overrides,
  };
}

export function shader(overrides: Partial<Shader> = {}): Shader {
  return {
    id: "shader",
    name: "Effect",
    sourcePath: "/test.fx",
    format: "reshadeFx",
    includePaths: [],
    texturePaths: [],
    requirements: { depthBuffer: false, externalTextures: false, runtimeParameters: false },
    ...overrides,
  };
}

export function preset(overrides: Partial<Preset> = {}): Preset {
  return {
    id: "preset",
    name: "Look",
    effects: [{ shaderId: "shader", enabled: true, parameters: {} }],
    ...overrides,
  };
}

export const emptyCatalog = (): Catalog => ({ schemaVersion: 1, games: [], shaders: [], presets: [], hiddenShaderIds: [] });

/** One game using one preset with one shader. */
export function catalog(overrides: Partial<Catalog> = {}): Catalog {
  return { schemaVersion: 1, games: [game()], shaders: [shader()], presets: [preset()], hiddenShaderIds: [], ...overrides };
}

export function backend(overrides: Partial<BackendDescriptor> = {}): BackendDescriptor {
  return {
    id: "vkbasalt",
    name: "vkBasalt",
    role: "primary",
    detectedPath: null,
    liveUpdates: false,
    inGameOverlay: null,
    managedBuild: false,
    capabilities: {
      shaderFormats: ["reshadeFx"],
      maxEffects: null,
      externalTextures: false,
      depthBuffer: false,
      runtimeParameters: false,
      effectOrdering: true,
      curatedParameters: false,
    },
    availability: { status: "available" },
    ...overrides,
  };
}

export function compatibility(
  level: CompatibilityResult["level"] = "supported",
  issues: CompatibilityResult["issues"] = [],
): CompatibilityResult {
  return { level, issues, renderingEvidence: [] };
}

/** A prepared launch; `compatibility` defaults to supported. */
export function plan(overrides: { compatibility?: CompatibilityResult; execution?: Partial<PreparationResult["execution"]> } = {}): PreparationResult {
  return {
    compatibility: overrides.compatibility ?? compatibility(),
    execution: {
      backendId: "vkbasalt",
      program: "/bin/true",
      arguments: [],
      workingDirectory: null,
      environment: {},
      generatedFiles: [],
      fileCopies: [],
      ...overrides.execution,
    },
  };
}

export function previewStatus(overrides: Partial<PreviewStatus> = {}): PreviewStatus {
  return {
    id: "run",
    phase: "live",
    presentation: "nativeWindow",
    scene: "texture",
    presetName: "Monochrome",
    backendId: "vkbasalt",
    evidenceDirectory: "/test/evidence",
    message: "Running",
    baselineReady: false,
    appliedReady: false,
    baselineFrame: 0,
    appliedFrame: 0,
    diagnostics: "",
    ...overrides,
  };
}

export function previewReadiness(overrides: Partial<PreviewReadiness> = {}): PreviewReadiness {
  return {
    scenes: [{ id: "texture", name: "Texture", description: "Test scene", tool: "vkmark", program: "/vkmark" }],
    missing: [],
    windowMissing: [],
    backendId: "vkbasalt",
    backendDescription: "Test backend",
    includedTool: null,
    ...overrides,
  };
}
