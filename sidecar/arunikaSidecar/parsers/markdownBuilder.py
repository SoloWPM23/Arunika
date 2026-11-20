"""Penyusun Markdown bersama untuk semua parser (SRC-09).

Setiap parser menambahkan blok (heading, paragraf, item daftar) lewat builder ini, sehingga
format Markdown hasil ekstraksi seragam dan offset halaman PDF bisa dicatat di satu tempat.
"""

import re
from dataclasses import dataclass, field

whitespaceRun = re.compile(r"[ \t ]+")


def cleanInline(text: str) -> str:
    """Merapikan spasi di dalam satu baris tanpa mengubah isi kata."""
    return whitespaceRun.sub(" ", text.replace("\r", " ").replace("\n", " ")).strip()


@dataclass
class extractedDocument:
    markdown: str
    title: str | None
    pageCount: int | None = None
    # Khusus PDF: [{"page": 1, "charStart": 0}, ...] (Schema.md 3.4).
    pageMap: list[dict] | None = None


@dataclass
class markdownBuilder:
    blocks: list[str] = field(default_factory=list)
    length: int = 0
    pageMap: list[dict] = field(default_factory=list)

    def append(self, block: str) -> None:
        if not block:
            return
        if self.blocks:
            self.length += 2  # pemisah "\n\n" antarblok
        self.blocks.append(block)
        self.length += len(block)

    def heading(self, level: int, text: str) -> None:
        text = cleanInline(text)
        if text:
            self.append("#" * max(1, min(level, 6)) + " " + text)

    def paragraph(self, text: str) -> None:
        self.append(cleanInline(text))

    def listItem(self, text: str, ordered: bool = False, index: int = 1) -> None:
        text = cleanInline(text)
        if text:
            self.append(f"{index}. {text}" if ordered else f"- {text}")

    def raw(self, text: str) -> None:
        """Blok yang sudah berupa Markdown (misalnya file .md atau blok kode)."""
        self.append(text.strip("\n"))

    def startPage(self, page: int) -> None:
        # Offset awal halaman berikutnya: blok pertama halaman itu dimulai setelah pemisah.
        start = self.length + (2 if self.blocks else 0)
        self.pageMap.append({"page": page, "charStart": start})

    def build(self) -> str:
        return "\n\n".join(self.blocks)
