// Tes kelengkapan terjemahan UI.
import { describe, expect, it } from "vitest";
import en from "./locales/en/common.json";
import id from "./locales/id/common.json";

// Pohon kunci terjemahan.
type tree = { [key: string]: string | tree };

// Meratakan pohon terjemahan menjadi kunci bertitik.
function flatten(node: tree, prefix = ""): Record<string, string> {
  return Object.entries(node).reduce<Record<string, string>>((all, [key, value]) => {
    const path = prefix ? `${prefix}.${key}` : key;
    return typeof value === "string" ? { ...all, [path]: value } : { ...all, ...flatten(value, path) };
  }, {});
}

// Menyatukan kunci jamak _one dan _other.
const baseKey = (key: string) => key.replace(/_(one|other)$/, "");

// Kunci terjemahan bahasa Inggris.
const enKeys = flatten(en);
// Kunci terjemahan bahasa Indonesia.
const idKeys = flatten(id);
// Semua file TSX mentah untuk memeriksa kunci yang dipakai.
const sources = import.meta.glob("./**/*.tsx", { query: "?raw", import: "default", eager: true }) as Record<
  string,
  string
>;

describe("translations", () => {
  it("have the same keys in English and Indonesian", () => {
    const enBase = new Set(Object.keys(enKeys).map(baseKey));
    const idBase = new Set(Object.keys(idKeys).map(baseKey));
    expect([...enBase].sort()).toEqual([...idBase].sort());
  });

  it("have no empty strings", () => {
    for (const [key, value] of Object.entries({ ...enKeys, ...idKeys })) {
      expect(value.trim(), key).not.toBe("");
    }
  });

  it("contain every literal key used in components", () => {
    const known = new Set(Object.keys(enKeys).map(baseKey));
    const used = Object.entries(sources)
      .filter(([path]) => !path.endsWith(".test.tsx"))
      .flatMap(([, code]) => [...code.matchAll(/\bt\("([\w.]+)"/g)].map((match) => match[1]));
    expect(used.length).toBeGreaterThan(0);
    for (const key of used) expect(known.has(key), key).toBe(true);
  });
});
