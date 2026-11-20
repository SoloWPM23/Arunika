"""Parser HTML dengan BeautifulSoup (SRC-09). Dipakai juga oleh parser EPUB.

Teks disimpan sebagai Markdown, bukan HTML (Architecture.md bagian 10): heading, paragraf,
daftar, blok kode, dan baris tabel. Navigasi, skrip, dan gaya dibuang.
"""

from bs4 import BeautifulSoup, NavigableString, Tag

from arunikaSidecar.parsers.markdownBuilder import cleanInline, extractedDocument, markdownBuilder

droppedTags = {"script", "style", "noscript", "nav", "footer", "aside", "form", "svg"}
# Kelas elemen yang hanya berisi tombol atau label antarmuka (misalnya "[ edit ]" di Wikipedia).
noiseClasses = {"mw-editsection"}
headingTags = {f"h{level}": level for level in range(1, 7)}
blockTags = {
    "p",
    "div",
    "section",
    "article",
    "main",
    "body",
    "header",
    "blockquote",
    "figure",
    "dd",
    "dt",
}


def renderInto(builder: markdownBuilder, node: Tag) -> None:
    """Menelusuri pohon HTML dan menambahkan blok Markdown sesuai urutan dokumen."""
    pending: list[str] = []

    def flush() -> None:
        text = cleanInline(" ".join(pending))
        pending.clear()
        if text:
            builder.paragraph(text)

    for child in node.children:
        if isinstance(child, NavigableString):
            if child.strip():
                pending.append(str(child))
            continue
        if not isinstance(child, Tag) or child.name in droppedTags:
            continue
        name = child.name
        if name in headingTags:
            flush()
            builder.heading(headingTags[name], child.get_text(" "))
        elif name in ("ul", "ol"):
            flush()
            ordered = name == "ol"
            for index, item in enumerate(child.find_all("li", recursive=False), start=1):
                builder.listItem(item.get_text(" "), ordered, index)
        elif name == "pre":
            flush()
            code = child.get_text().strip("\n")
            if code.strip():
                builder.raw(f"```\n{code}\n```")
        elif name == "table":
            flush()
            for row in child.find_all("tr"):
                cells = [cleanInline(cell.get_text(" ")) for cell in row.find_all(["th", "td"])]
                if any(cells):
                    builder.paragraph("| " + " | ".join(cells) + " |")
        elif name in blockTags or name == "li":
            flush()
            renderInto(builder, child)
        elif name == "br":
            pending.append(" ")
        else:
            pending.append(child.get_text(" "))
    flush()


def removeNoise(soup: BeautifulSoup) -> None:
    """Membuang elemen antarmuka di mana pun letaknya, termasuk di dalam heading."""
    for element in soup.find_all(class_=lambda value: value in noiseClasses):
        element.decompose()


def paragraphChars(node: Tag) -> int:
    paragraphs = [node] if node.name == "p" else node.find_all("p")
    return sum(len(paragraph.get_text()) for paragraph in paragraphs)


def contentRoot(soup: BeautifulSoup) -> Tag:
    """Elemen terdalam yang memuat minimal 80% teks paragraf halaman.

    Dengan cara ini menu, pemilih bahasa, dan sidebar di sekitar isi utama ikut terbuang
    tanpa aturan khusus per situs.
    """
    node = soup.body or soup
    total = paragraphChars(node)
    if total < 200:
        return soup.find("main") or soup.find("article") or node
    while True:
        dominant = next(
            (
                child
                for child in node.find_all(recursive=False)
                if child.name not in droppedTags and paragraphChars(child) >= 0.8 * total
            ),
            None,
        )
        if dominant is None or dominant.name == "p":
            return node
        node = dominant


def htmlToDocument(html: str | bytes) -> extractedDocument:
    soup = BeautifulSoup(html, "lxml")
    removeNoise(soup)
    title = cleanInline(soup.title.get_text()) if soup.title else None
    root = contentRoot(soup)
    builder = markdownBuilder()
    headline = soup.find("h1")
    # Judul halaman sering berada di luar isi utama; tetap dijadikan heading pertama.
    if headline is not None and root.find("h1") is None:
        builder.heading(1, headline.get_text(" "))
    renderInto(builder, root)
    return extractedDocument(builder.build(), title or None)


def parseHtml(path: str) -> extractedDocument:
    with open(path, "rb") as file:
        return htmlToDocument(file.read())
