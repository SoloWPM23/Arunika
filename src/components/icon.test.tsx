// Tes komponen Icon.
import { render } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { Icon, iconSvgs } from "./icon";

// Semua file TSX mentah untuk memeriksa nama ikon yang dipakai.
const sources = import.meta.glob("../**/*.tsx", { query: "?raw", import: "default", eager: true }) as Record<
  string,
  string
>;

describe("Icon", () => {
  it("loads all 70 icons exported from figCraft", () => {
    expect(Object.keys(iconSvgs)).toHaveLength(70);
    for (const svg of Object.values(iconSvgs)) expect(svg).toMatch(/^<svg[^>]+viewBox="0 0 18 18"/);
  });

  it("renders the svg with currentColor and hides it from assistive technology", () => {
    const { container } = render(<Icon name="search" size={20} />);
    const wrapper = container.firstElementChild as HTMLElement;
    expect(wrapper).toHaveAttribute("aria-hidden", "true");
    expect(wrapper.style.width).toBe("20px");
    expect(wrapper.innerHTML).toContain("currentColor");
  });

  it("rejects unknown icon names", () => {
    expect(() => render(<Icon name="doesNotExist" />)).toThrow("Unknown icon: doesNotExist");
  });

  it("only references icons that exist", () => {
    const names = Object.entries(sources)
      .filter(([path]) => !path.endsWith(".test.tsx"))
      .flatMap(([, code]) => [...code.matchAll(/\b(?:name|icon)[=:]\s*"([a-zA-Z]+)"/g)].map((m) => m[1]));
    expect(names.length).toBeGreaterThan(0);
    for (const name of names) expect(iconSvgs[name], name).toBeDefined();
  });
});
