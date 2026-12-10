# Pemilih parser sesuai jenis sumber.
from arunikaSidecar.parsers.docxParser import parseDocx
from arunikaSidecar.parsers.epubParser import parseEpub
from arunikaSidecar.parsers.htmlParser import parseHtml
from arunikaSidecar.parsers.markdownBuilder import extractedDocument
from arunikaSidecar.parsers.pdfParser import parsePdf
from arunikaSidecar.parsers.textParser import parseMarkdown, parseText
from arunikaSidecar.runtimeAdapter import runtimeError

# Parser untuk setiap jenis sumber.
parsersByKind = {
    "pdf": parsePdf,
    "docx": parseDocx,
    "txt": parseText,
    "markdown": parseMarkdown,
    "epub": parseEpub,
    "html": parseHtml,
    "pastedText": parseMarkdown,
    "note": parseMarkdown,
}


# Mengekstrak dokumen dengan parser yang sesuai dan menolak hasil tanpa teks.
def extractDocument(path: str, kind: str) -> extractedDocument:
    parser = parsersByKind.get(kind)
    if parser is None:
        raise runtimeError("unsupportedContent", f"unsupported source kind: {kind}")
    document = parser(path)
    if not document.markdown.strip():
        raise runtimeError("unsupportedContent", "no text could be extracted from this source")
    return document
