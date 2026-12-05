import type { PresetEffect } from "../../types/domain";

type ParameterMap = PresetEffect["parameters"];

const NUMBER = /^[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?$/;

export function parseParameterText(input: string): ParameterMap {
  const parameters: ParameterMap = {};
  for (const [index, sourceLine] of input.split("\n").entries()) {
    const line = sourceLine.trim();
    if (!line) continue;
    const separator = line.indexOf("=");
    if (separator <= 0) {
      throw new Error(`Parameter line ${index + 1} must use name=value.`);
    }
    const name = line.slice(0, separator).trim();
    const rawValue = line.slice(separator + 1).trim();
    if (!name) throw new Error(`Parameter line ${index + 1} has an empty name.`);
    if ([...name].length > 120) {
      throw new Error(`Parameter ${name} cannot exceed 120 characters.`);
    }
    if (Object.hasOwn(parameters, name)) {
      throw new Error(`Parameter ${name} is declared more than once.`);
    }
    parameters[name] = parseValue(rawValue, index + 1);
  }
  return parameters;
}

export function formatParameterText(parameters: ParameterMap): string {
  return Object.entries(parameters)
    .map(([name, value]) => `${name}=${typeof value === "string" ? JSON.stringify(value) : String(value)}`)
    .join("\n");
}

function parseValue(value: string, line: number): string | number | boolean {
  if (value === "true") return true;
  if (value === "false") return false;
  if (NUMBER.test(value)) {
    const number = Number(value);
    if (!Number.isFinite(number)) {
      throw new Error(`Parameter line ${line} must contain a finite number.`);
    }
    return number;
  }
  if (value.startsWith('"')) {
    try {
      const parsed: unknown = JSON.parse(value);
      if (typeof parsed !== "string") throw new Error("not a string");
      return parsed;
    } catch {
      throw new Error(`Parameter line ${line} contains an invalid quoted string.`);
    }
  }
  return value;
}
