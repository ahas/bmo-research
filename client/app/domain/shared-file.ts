// What the files the console shares are read by: JSON of one format and version whose contents are of
// that format's shape.

/** Why a file is not read: not JSON, a file of another kind, a version not read here, or contents of another shape. */
export type FileFault = "json" | "format" | "version" | "shape";

export type Check = (value: unknown) => boolean;

export const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);
export const text: Check = (value) => typeof value === "string";
export const flag: Check = (value) => typeof value === "boolean";
export const oneOf = (...allowed: unknown[]): Check => (value) => allowed.includes(value);
export const orNull = (check: Check): Check => (value) => value === null || check(value);
export const optional = (check: Check): Check => (value) => value === undefined || check(value);
export const listOf = (check: Check): Check => (value) => Array.isArray(value) && value.every(check);

/** Every field passing its check and nothing beside them. */
export const shape = (fields: Record<string, Check>): Check => (value) =>
  isRecord(value) &&
  Object.keys(value).every((key) => Object.hasOwn(fields, key)) &&
  Object.entries(fields).every(([key, check]) => check(value[key]));

/** A file's contents where it is JSON of the format and version asked for; their shape is the caller's to check. */
export function readSharedFile(source: string, format: string, version: number): { value: Record<string, unknown>; fault: null } | { value: null; fault: FileFault } {
  let value: unknown;

  try {
    value = JSON.parse(source);
  } catch {
    return { value: null, fault: "json" };
  }

  if (!isRecord(value) || value.format !== format) return { value: null, fault: "format" };
  if (value.version !== version) return { value: null, fault: "version" };

  return { value, fault: null };
}
