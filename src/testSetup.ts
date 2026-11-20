import "@testing-library/jest-dom/vitest";
import { cleanup } from "@testing-library/react";
import { afterEach, vi } from "vitest";
import "./i18n";

// Tanpa globals Vitest, Testing Library tidak membersihkan render otomatis.
afterEach(cleanup);

// jsdom tidak menyediakan matchMedia; tes memakai tema terang.
if (!window.matchMedia) {
  window.matchMedia = (query: string) =>
    ({
      matches: false,
      media: query,
      addEventListener: () => {},
      removeEventListener: () => {},
    }) as unknown as MediaQueryList;
}

// jsdom tidak menyediakan scrollIntoView; source viewer memakainya untuk menggulir ke sitasi.
Element.prototype.scrollIntoView = vi.fn();
