# Parser EPUB menjadi Markdown.
import ebooklib
from bs4 import BeautifulSoup
from ebooklib import epub

from arunikaSidecar.parsers.htmlParser import removeNoise, renderInto
from arunikaSidecar.parsers.markdownBuilder import extractedDocument, markdownBuilder
from arunikaSidecar.runtimeAdapter import runtimeError


# Mengubah setiap dokumen di spine EPUB menjadi Markdown lewat renderer HTML.
def parseEpub(path: str) -> extractedDocument:

    try:
        book = epub.read_epub(path, options={"ignore_ncx": True})
    except Exception as error:
        raise runtimeError("parseFailed", f"this EPUB could not be opened: {error}")
    builder = markdownBuilder()
    for itemId, _linear in book.spine:
        item = book.get_item_with_id(itemId)
        if item is None or item.get_type() != ebooklib.ITEM_DOCUMENT:
            continue
        soup = BeautifulSoup(item.get_content(), "lxml")
        removeNoise(soup)
        renderInto(builder, soup.body or soup)
    titles = book.get_metadata("DC", "title")
    title = titles[0][0] if titles else None
    return extractedDocument(builder.build(), title or None)
