# Penyusun Markdown bersama untuk semua parser.
import re
from dataclasses import dataclass, field

whitespaceRun = re.compile(r"[ \t ]+")


# Merapikan spasi dan baris baru di dalam satu baris teks.
def cleanInline(text: str) -> str:
    return whitespaceRun.sub(" ", text.replace("\r", " ").replace("\n", " ")).strip()


# Hasil ekstraksi: Markdown, judul, jumlah halaman, dan peta halaman.
@dataclass
class extractedDocument:
    markdown: str
    title: str | None
    pageCount: int | None = None
    pageMap: list[dict] | None = None


# Penyusun blok Markdown yang mencatat offset awal setiap halaman.
@dataclass
class markdownBuilder:
    blocks: list[str] = field(default_factory=list)
    length: int = 0
    pageMap: list[dict] = field(default_factory=list)

    # Menambahkan blok dan memperbarui panjang total.
    def append(self, block: str) -> None:
        if not block:
            return
        if self.blocks:
            self.length += 2
        self.blocks.append(block)
        self.length += len(block)

    # Menambahkan heading dengan level 1 sampai 6.
    def heading(self, level: int, text: str) -> None:
        text = cleanInline(text)
        if text:
            self.append("#" * max(1, min(level, 6)) + " " + text)

    # Menambahkan paragraf.
    def paragraph(self, text: str) -> None:
        self.append(cleanInline(text))

    # Menambahkan item daftar bernomor atau berpoin.
    def listItem(self, text: str, ordered: bool = False, index: int = 1) -> None:
        text = cleanInline(text)
        if text:
            self.append(f"{index}. {text}" if ordered else f"- {text}")

    # Menambahkan blok yang sudah berupa Markdown.
    def raw(self, text: str) -> None:
        self.append(text.strip("\n"))

    # Mencatat offset awal halaman berikutnya.
    def startPage(self, page: int) -> None:
        start = self.length + (2 if self.blocks else 0)
        self.pageMap.append({"page": page, "charStart": start})

    # Menggabungkan semua blok menjadi Markdown.
    def build(self) -> str:
        return "\n\n".join(self.blocks)
