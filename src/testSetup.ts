// Persiapan lingkungan tes Vitest: jest-dom, i18n, matchMedia, dan scrollIntoView tiruan.
import "@testing-library/jest-dom/vitest";
import { cleanup } from "@testing-library/react";
import { afterEach, vi } from "vitest";
import "./i18n";

afterEach(cleanup);

if (!window.matchMedia) {
  window.matchMedia = (query: string) =>
    ({
      matches: false,
      media: query,
      addEventListener: () => {},
      removeEventListener: () => {},
    }) as unknown as MediaQueryList;
}

Element.prototype.scrollIntoView = vi.fn();
