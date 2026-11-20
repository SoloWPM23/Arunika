"""Parser EPUB dengan ebooklib (SRC-09). Setiap dokumen di spine diubah lewat parser HTML."""

import ebooklib
from bs4 import BeautifulSoup
from ebooklib import epub

from arunikaSidecar.parsers.htmlParser import removeNoise, renderInto
from arunikaSidecar.parsers.markdownBuilder import extractedDocument, markdownBuilder
from arunikaSidecar.runtimeAdapter import runtimeError


def parseEpub(path: str) -> extractedDocument:

    try:
        book = epub.read_epub(path, options={"ignore_ncx": True})
    except Exception as error:
        raise runtimeError("parseFailed", f"this EPUB could not be opened: {error}")
    builder = markdownBuilder()
    # Urutan baca mengikuti spine; item yang bukan dokumen (gambar, CSS) dilewati.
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
