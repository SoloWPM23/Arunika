# Parser HTML menjadi Markdown, dipakai juga oleh parser EPUB.
from bs4 import BeautifulSoup, NavigableString, Tag

from arunikaSidecar.parsers.markdownBuilder import cleanInline, extractedDocument, markdownBuilder

# Tag yang dibuang beserta isinya.
droppedTags = {"script", "style", "noscript", "nav", "footer", "aside", "form", "svg"}
# Kelas elemen yang hanya berisi kontrol antarmuka.
noiseClasses = {"mw-editsection"}
headingTags = {f"h{level}": level for level in range(1, 7)}
# Tag yang diperlakukan sebagai blok.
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


# Menelusuri elemen HTML dan menambahkan blok Markdown sesuai urutan dokumen.
def renderInto(builder: markdownBuilder, node: Tag) -> None:
    pending: list[str] = []

    # Menulis teks inline yang tertunda sebagai satu paragraf.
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


# Membuang elemen antarmuka di seluruh dokumen.
def removeNoise(soup: BeautifulSoup) -> None:
    for element in soup.find_all(class_=lambda value: value in noiseClasses):
        element.decompose()


# Menghitung jumlah karakter paragraf di dalam elemen.
def paragraphChars(node: Tag) -> int:
    paragraphs = [node] if node.name == "p" else node.find_all("p")
    return sum(len(paragraph.get_text()) for paragraph in paragraphs)


# Mencari elemen terdalam yang memuat minimal 80% teks paragraf halaman.
def contentRoot(soup: BeautifulSoup) -> Tag:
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


# Mengubah teks HTML menjadi dokumen Markdown beserta judulnya.
def htmlToDocument(html: str | bytes) -> extractedDocument:
    soup = BeautifulSoup(html, "lxml")
    removeNoise(soup)
    title = cleanInline(soup.title.get_text()) if soup.title else None
    root = contentRoot(soup)
    builder = markdownBuilder()
    headline = soup.find("h1")
    if headline is not None and root.find("h1") is None:
        builder.heading(1, headline.get_text(" "))
    renderInto(builder, root)
    return extractedDocument(builder.build(), title or None)


# Membaca file HTML dan mengubahnya menjadi dokumen.
def parseHtml(path: str) -> extractedDocument:
    with open(path, "rb") as file:
        return htmlToDocument(file.read())
