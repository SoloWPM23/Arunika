# Tes parser PDF, DOCX, HTML, EPUB, teks, dan Markdown.
from pathlib import Path

import pymupdf
import pytest
from docx import Document
from ebooklib import epub

from arunikaSidecar.parsers import extractDocument
from arunikaSidecar.rpcServer import rpcError

# Folder fixture eval.
evalFixtures = Path(__file__).parents[2] / "eval" / "fixtures"


# Membuat PDF dua halaman dengan heading, isi, dan watermark vertikal.
def makePdf(path: Path) -> None:
    doc = pymupdf.open()
    page = doc.new_page()
    page.insert_text((72, 72), "Local Models on Laptops", fontsize=20)
    page.insert_text((72, 110), "1. Memory budgets", fontsize=12)
    body = "Quantized weights need about four bits per parameter on average. " * 3
    page.insert_textbox(pymupdf.Rect(72, 120, 540, 300), body, fontsize=9)
    page.insert_text((20, 700), "arXiv watermark text", fontsize=20, rotate=90)
    second = doc.new_page()
    second.insert_text((72, 72), "2. Context length", fontsize=12)
    second.insert_textbox(
        pymupdf.Rect(72, 90, 540, 300), "Longer contexts grow the cache. " * 4, fontsize=9
    )
    doc.save(path)


# PDF menyimpan heading dan halaman serta melewati teks miring.
def testPdfKeepsHeadingsPagesAndSkipsRotatedText(tmp_path):
    path = tmp_path / "paper.pdf"
    makePdf(path)
    document = extractDocument(str(path), "pdf")
    assert document.pageCount == 2
    assert document.markdown.startswith("# Local Models on Laptops")
    assert "## 1. Memory budgets" in document.markdown
    assert "## 2. Context length" in document.markdown
    assert "watermark" not in document.markdown
    second = document.pageMap[1]
    assert second["page"] == 2
    assert document.markdown[second["charStart"] :].startswith("## 2. Context length")


# PDF hasil scan ditolak.
def testScannedPdfIsUnsupported(tmp_path):
    path = tmp_path / "scan.pdf"
    doc = pymupdf.open()
    page = doc.new_page()
    pixmap = pymupdf.Pixmap(pymupdf.csRGB, pymupdf.IRect(0, 0, 50, 50), 0)
    pixmap.clear_with(200)
    page.insert_image(pymupdf.Rect(72, 72, 300, 300), pixmap=pixmap)
    doc.save(path)
    with pytest.raises(rpcError) as raised:
        extractDocument(str(path), "pdf")
    assert raised.value.kind == "unsupportedContent"
    assert "OCR" in raised.value.message


# PDF rusak gagal di-parse.
def testCorruptPdfFailsToParse(tmp_path):
    path = tmp_path / "broken.pdf"
    path.write_bytes(b"%PDF-1.7 not really a pdf")
    with pytest.raises(rpcError) as raised:
        extractDocument(str(path), "pdf")
    assert raised.value.kind in ("parseFailed", "unsupportedContent")


# Gaya DOCX dipetakan ke Markdown.
def testDocxMapsStylesToMarkdown(tmp_path):
    path = tmp_path / "notes.docx"
    document = Document()
    document.add_heading("Chunking notes", level=1)
    document.add_paragraph("Chunks are about four hundred tokens.")
    document.add_heading("Overlap", level=2)
    document.add_paragraph("First point", style="List Bullet")
    document.add_paragraph("Second point", style="List Number")
    table = document.add_table(rows=1, cols=2)
    table.rows[0].cells[0].text = "Model"
    table.rows[0].cells[1].text = "Dimensions"
    document.save(path)
    extracted = extractDocument(str(path), "docx")
    assert extracted.title == "Chunking notes"
    assert extracted.markdown.split("\n\n") == [
        "# Chunking notes",
        "Chunks are about four hundred tokens.",
        "## Overlap",
        "- First point",
        "1. Second point",
        "| Model | Dimensions |",
    ]


# HTML memakai isi utama dan membuang elemen antarmuka.
def testHtmlUsesMainContentAndDropsChrome(tmp_path):
    path = tmp_path / "page.html"
    paragraph = "Random forests average many decision trees trained on bootstrap samples. " * 5
    path.write_text(
        f"""<html><head><title>Random forest</title><script>var x = 1;</script></head><body>
        <nav><a href="/">Home</a></nav>
        <div class="languages"><ul><li>Deutsch</li><li>Español</li></ul></div>
        <div id="content"><h1>Random forest</h1>
          <h2>History <span class="mw-editsection">[ edit ]</span></h2>
          <p>{paragraph}</p><ul><li>Bagging</li><li>Boosting</li></ul>
          <pre>fit(X, y)</pre></div>
        <footer>Copyright</footer></body></html>""",
        encoding="utf-8",
    )
    document = extractDocument(str(path), "html")
    assert document.title == "Random forest"
    blocks = document.markdown.split("\n\n")
    assert blocks[:2] == ["# Random forest", "## History"]
    assert "- Bagging" in blocks and "```\nfit(X, y)\n```" in document.markdown
    for noise in ("Deutsch", "Home", "Copyright", "var x", "[ edit ]"):
        assert noise not in document.markdown


# EPUB dibaca sesuai urutan spine.
def testEpubReadsSpineInOrder(tmp_path):
    path = tmp_path / "book.epub"
    book = epub.EpubBook()
    book.set_identifier("arunika-test")
    book.set_title("Small Book")
    book.set_language("en")
    chapters = []
    for index, text in enumerate(["First chapter text.", "Second chapter text."], start=1):
        chapter = epub.EpubHtml(title=f"Chapter {index}", file_name=f"c{index}.xhtml", lang="en")
        chapter.content = f"<h1>Chapter {index}</h1><p>{text}</p>"
        book.add_item(chapter)
        chapters.append(chapter)
    book.toc = chapters
    book.spine = chapters
    book.add_item(epub.EpubNcx())
    book.add_item(epub.EpubNav())
    epub.write_epub(str(path), book)
    document = extractDocument(str(path), "epub")
    assert document.title == "Small Book"
    assert document.markdown.split("\n\n") == [
        "# Chapter 1",
        "First chapter text.",
        "# Chapter 2",
        "Second chapter text.",
    ]


# Teks biasa dan Markdown.
def testTextAndMarkdown(tmp_path):
    text = tmp_path / "plain.txt"
    text.write_bytes("Line one\r\ncontinues here.\r\n\r\nSecond   paragraph.".encode("cp1252"))
    assert (
        extractDocument(str(text), "txt").markdown
        == "Line one continues here.\n\nSecond paragraph."
    )
    markdown = tmp_path / "notes.md"
    markdown.write_text("﻿# Title\n\nSome *text*.\n\n- a\n- b\n", encoding="utf-8")
    document = extractDocument(str(markdown), "markdown")
    assert document.title == "Title"
    assert document.markdown == "# Title\n\nSome *text*.\n\n- a\n- b"


# Teks Unicode 16-bit dengan BOM terbaca utuh.
def testUtf16TextIsDecoded(tmp_path):
    text = tmp_path / "unicode.txt"
    text.write_bytes("Halo dunia.\r\n\r\nParagraf kedua.".encode("utf-16"))
    assert extractDocument(str(text), "txt").markdown == "Halo dunia.\n\nParagraf kedua."


# File yang bukan DOCX gagal di-parse dengan jenis parseFailed.
def testFileThatIsNotADocxFailsToParse(tmp_path):
    path = tmp_path / "old.docx"
    path.write_bytes(b"not a zip archive")
    with pytest.raises(rpcError) as raised:
        extractDocument(str(path), "docx")
    assert raised.value.kind == "parseFailed"


# Sumber kosong ditolak.
def testEmptySourceIsUnsupported(tmp_path):
    path = tmp_path / "empty.txt"
    path.write_text("   \n\n  ", encoding="utf-8")
    with pytest.raises(rpcError) as raised:
        extractDocument(str(path), "txt")
    assert raised.value.kind == "unsupportedContent"


# Fixture eval mempertahankan struktur heading-nya.
@pytest.mark.parametrize(
    ("name", "kind", "headings"),
    [
        (
            "featureImportanceGuidedRandomForest.pdf",
            "pdf",
            ["## 2. Related Works", "### 3.1 Permutation Importance"],
        ),
        ("randomForestWikipedia.html", "html", ["# Random forest", "## History"]),
        ("syntheticMinorityOver-samplingTechnique.md", "markdown", ["## 1. Introduction"]),
    ],
)
def testEvalFixturesKeepTheirStructure(name, kind, headings):
    document = extractDocument(str(evalFixtures / name), kind)
    blocks = document.markdown.split("\n\n")
    for heading in headings:
        assert heading in blocks
