from pathlib import Path

import pytest

from arunikaSidecar.chunker import (
    blockStarts,
    chunkMarkdown,
    headingPathAt,
    headingSpans,
    loadTokenizer,
)
from arunikaSidecar.parsers import extractDocument

evalFixtures = Path(__file__).parents[2] / "eval" / "fixtures"


def paragraph(sentence: str, repeat: int) -> str:
    return " ".join([sentence] * repeat)


def testShortTextIsOneChunk():
    markdown = "# Notes\n\nA short paragraph."
    chunks = chunkMarkdown(markdown)
    assert len(chunks) == 1
    only = chunks[0]
    assert (only.charStart, only.charEnd, only.text) == (0, len(markdown), markdown)
    assert only.headingPath == "Notes"
    assert only.tokenCount == len(loadTokenizer().encode(markdown, add_special_tokens=False).ids)


def testLongTextRespectsTargetOverlapAndOffsets():
    markdown = "\n\n".join(
        paragraph(f"Sentence number {index} about retrieval.", 6) for index in range(40)
    )
    chunks = chunkMarkdown(markdown, target=120, overlap=20)
    assert len(chunks) > 3
    for chunk in chunks:
        assert markdown[chunk.charStart : chunk.charEnd] == chunk.text
        assert chunk.tokenCount <= 120
    for previous, current in zip(chunks, chunks[1:]):
        # Overlap: chunk berikutnya dimulai sebelum chunk sebelumnya berakhir, tetapi tetap maju.
        assert previous.charStart < current.charStart < previous.charEnd
    assert chunks[-1].charEnd == len(markdown)


def testChunksEndAtBlockBoundaries():
    # Akhir chunk jatuh di akhir blok; awal chunk boleh di tengah blok karena overlap.
    markdown = "\n\n".join(paragraph(f"Block {index} text.", 12) for index in range(20))
    chunks = chunkMarkdown(markdown, target=120, overlap=20)
    assert len(chunks) > 3
    assert all(markdown[chunk.charEnd : chunk.charEnd + 2] in ("\n\n", "") for chunk in chunks)


def testHeadingStartsANewChunkWithoutOverlap():
    first = paragraph("Memory budgets matter for local models.", 45)
    second = paragraph("Context length grows the cache.", 45)
    markdown = f"# Guide\n\n## Memory\n\n{first}\n\n## Context\n\n{second}"
    chunks = chunkMarkdown(markdown, target=400, overlap=50)
    contextStart = markdown.index("## Context")
    assert any(chunk.charStart == contextStart for chunk in chunks)
    starting = next(chunk for chunk in chunks if chunk.charStart == contextStart)
    assert starting.headingPath == "Guide > Context"
    before = [chunk for chunk in chunks if chunk.charStart < contextStart]
    assert all(chunk.charEnd <= contextStart for chunk in before)


def testHeadingPathFollowsLevels():
    markdown = "# A\n\n## B\n\ntext\n\n### C\n\nmore\n\n## D\n\nend"
    spans = headingSpans(markdown, blockStarts(markdown))
    assert headingPathAt(spans, markdown.index("more")) == "A > B > C"
    assert headingPathAt(spans, markdown.index("end")) == "A > D"
    assert headingPathAt(spans, 0) == "A"


def testPdfChunksCarryPages():
    markdown = (
        "# Title\n\n" + paragraph("Page one text.", 60) + "\n\n" + paragraph("Page two text.", 60)
    )
    pageMap = [{"page": 1, "charStart": 0}, {"page": 2, "charStart": markdown.index("Page two")}]
    chunks = chunkMarkdown(markdown, pageMap, target=100, overlap=10)
    assert chunks[0].pageStart == 1
    assert chunks[-1].pageEnd == 2
    assert (
        any(chunk.pageStart == 1 and chunk.pageEnd == 2 for chunk in chunks)
        or chunks[-1].pageStart == 2
    )


def testEmptyTextHasNoChunks():
    assert chunkMarkdown("") == []


@pytest.mark.parametrize(
    ("name", "kind"),
    [
        ("featureImportanceGuidedRandomForest.pdf", "pdf"),
        ("randomForestWikipedia.html", "html"),
        ("syntheticMinorityOver-samplingTechnique.md", "markdown"),
    ],
)
def testEvalFixturesSatisfyOffsetPropertyAndCoverEverything(name, kind):
    document = extractDocument(str(evalFixtures / name), kind)
    chunks = chunkMarkdown(document.markdown, document.pageMap)
    assert chunks
    for chunk in chunks:
        assert document.markdown[chunk.charStart : chunk.charEnd] == chunk.text
        assert 0 < chunk.tokenCount <= 400
    for previous, current in zip(chunks, chunks[1:]):
        assert not document.markdown[previous.charEnd : current.charStart].strip()
