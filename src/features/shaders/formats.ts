import type { Shader } from "../../types/domain";

/** Display names for shader formats, shared by every view that shows one. */
export const FORMAT_LABEL: Record<Shader["format"], string> = {
  reshadeFx: "ReShade FX",
  glslFragment: "GLSL",
  lutCube: "LUT .cube",
  lutPng: "LUT .png",
};

export const FORMAT_OPTIONS = (Object.keys(FORMAT_LABEL) as Array<Shader["format"]>)
  .map((value) => ({ value, label: FORMAT_LABEL[value] }));

/** File extensions of each format, without the dot. */
const FORMAT_EXTENSIONS: Record<Shader["format"], readonly string[]> = {
  reshadeFx: ["fx"],
  glslFragment: ["glsl", "frag"],
  lutCube: ["cube"],
  lutPng: ["png"],
};

/** Every extension the import dialog offers. */
export const SHADER_EXTENSIONS = Object.values(FORMAT_EXTENSIONS).flat();

/** The format a file's extension stands for, if it is a known one. */
export function formatForPath(path: string): Shader["format"] | null {
  const extension = path.split(".").pop()?.toLowerCase() ?? "";
  const formats = Object.keys(FORMAT_EXTENSIONS) as Array<Shader["format"]>;
  return formats.find((format) => FORMAT_EXTENSIONS[format].includes(extension)) ?? null;
}
