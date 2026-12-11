# Tes method ingest: source guide, ekstraksi, dan embedding.
import asyncio
import os
import time
from pathlib import Path

import pytest

from arunikaSidecar.ingestHandlers import extractAndChunk, registerIngestHandlers
from arunikaSidecar.lmStudioAdapter import lmStudioAdapter
from arunikaSidecar.rpcServer import rpcError, rpcServer
from arunikaSidecar.runtimeAdapter import runtimeError
from arunikaSidecar.runtimeConfig import runtimeState
from arunikaSidecar.sourceGuide import guideCombine, guidePart
from testRpcServer import serveMessages

# Folder fixture eval.
evalFixtures = Path(__file__).parents[2] / "eval" / "fixtures"


# Adapter palsu yang mengembalikan jawaban berurutan dan mencatat panggilan.
class fakeAdapter:
    embeddingModel = "fake-embedding"

    # Menyimpan jawaban yang disiapkan.
    def __init__(self, answers: list):
        self.answers = list(answers)
        self.calls: list[dict] = []

    # Mengembalikan jawaban berikutnya atau melempar error yang disiapkan.
    async def chatJson(self, messages, jsonSchema, schemaName, options=None):
        self.calls.append({"messages": messages, "schema": jsonSchema})
        answer = self.answers.pop(0)
        if isinstance(answer, Exception):
            raise answer
        return answer

    # Mengembalikan vektor tiruan dan mencatat jenis embedding.
    async def embed(self, texts, kind):
        self.calls.append({"texts": texts, "kind": kind})
        return [[float(len(text)), 1.0] for text in texts]


# Guide contoh yang valid.
goodGuide = {
    "summary": "The paper adds feature sampling to random forests. It tunes them with annealing.",
    "topics": ["Random forests", "Feature importance", "Simulated annealing"],
}


# Guide seluruh sumber meminta bentuk akhir dalam bahasa output.
def testWholeSourceGuideAsksForFinalShapeInTheOutputLanguage():
    adapter = fakeAdapter([goodGuide])
    result = asyncio.run(guidePart(adapter, ["chunk one", "chunk two"], "id", isWholeSource=True))
    assert result == goodGuide
    system = adapter.calls[0]["messages"][0]["content"]
    assert "Write in Indonesian" in system and "3 to 5 sentences" in system
    assert adapter.calls[0]["schema"]["properties"]["topics"]["minItems"] == 3
    assert adapter.calls[0]["messages"][1]["content"] == "chunk one\n\nchunk two"


# Guide mencoba ulang output tidak valid lalu berhasil.
def testGuideRetriesInvalidOutputThenSucceeds():
    adapter = fakeAdapter(
        [
            runtimeError("invalidStructuredOutput", "bad json"),
            {"summary": "", "topics": ["a"]},
            goodGuide,
        ]
    )
    assert asyncio.run(guidePart(adapter, ["text"], "en", isWholeSource=True)) == goodGuide
    assert len(adapter.calls) == 3


# Guide berhenti setelah tiga percobaan.
def testGuideGivesUpAfterThreeAttempts():
    adapter = fakeAdapter([{"summary": "x", "topics": ["only one"]}] * 3)
    with pytest.raises(rpcError) as raised:
        asyncio.run(guidePart(adapter, ["text"], "en", isWholeSource=True))
    assert raised.value.kind == "invalidStructuredOutput"


# Error runtime tidak dicoba ulang.
def testRuntimeErrorsAreNotRetried():
    adapter = fakeAdapter([runtimeError("runtimeUnavailable", "down"), goodGuide])
    with pytest.raises(rpcError) as raised:
        asyncio.run(guidePart(adapter, ["text"], "en", isWholeSource=False))
    assert raised.value.kind == "runtimeUnavailable"
    assert len(adapter.calls) == 1


# Penggabungan mencantumkan setiap bagian.
def testCombineListsEveryPart():
    adapter = fakeAdapter([goodGuide])
    parts = [
        {"summary": "First half.", "topics": ["A"]},
        {"summary": "Second half.", "topics": ["B"]},
    ]
    asyncio.run(guideCombine(adapter, parts, "en"))
    listing = adapter.calls[0]["messages"][1]["content"]
    assert "Part 1: First half.\nTopics: A" in listing and "Part 2: Second half." in listing


# Banyak bagian digabung per kelompok sehingga setiap prompt memuat paling banyak satu kelompok.
def testManyPartsAreCombinedInBatches():
    adapter = fakeAdapter([goodGuide] * 4)
    parts = [{"summary": f"Part {index}.", "topics": ["T"]} for index in range(30)]
    assert asyncio.run(guideCombine(adapter, parts, "en")) == goodGuide
    listings = [call["messages"][1]["content"] for call in adapter.calls]
    assert [listing.count("Topics:") for listing in listings] == [12, 12, 6, 3]


# Ekstraksi mengembalikan Markdown dan chunk yang sesuai offset.
def testExtractReturnsMarkdownAndChunksThatMatchOffsets(tmp_path):
    path = tmp_path / "notes.md"
    path.write_text("# Notes\n\nShort text about SMOTE.", encoding="utf-8")
    result = extractAndChunk(str(path), "markdown")
    assert result["title"] == "Notes"
    chunk = result["chunks"][0]
    assert result["markdown"][chunk["charStart"] : chunk["charEnd"]] == chunk["text"]
    assert set(chunk) == {
        "text",
        "charStart",
        "charEnd",
        "pageStart",
        "pageEnd",
        "headingPath",
        "tokenCount",
    }


# Method RPC melaporkan parameter kosong dan runtime yang belum dikonfigurasi.
def testRpcMethodsReportMissingParamsAndUnconfiguredRuntime(tmp_path):
    path = tmp_path / "a.txt"
    path.write_text("Hello there.", encoding="utf-8")
    responses = serveMessages(
        [
            {
                "jsonrpc": "2.0",
                "id": 1,
                "method": "source.extract",
                "params": {"path": str(path), "kind": "txt"},
            },
            {"jsonrpc": "2.0", "id": 2, "method": "source.extract", "params": {"path": str(path)}},
            {"jsonrpc": "2.0", "id": 3, "method": "embed.query", "params": {"text": "q"}},
        ]
    )
    byId = {response["id"]: response for response in responses}
    assert byId[1]["result"]["markdown"] == "Hello there."
    assert byId[2]["error"]["code"] == -32602
    assert byId[3]["error"]["data"]["kind"] == "runtimeUnavailable"


# Method embed memakai jenis document dan query.
def testEmbedMethodsUseDocumentAndQueryKinds():
    # Menjalankan kedua method embed.
    async def run():
        server = rpcServer(lambda data: None)
        state = runtimeState()
        state.adapter = fakeAdapter([])
        registerIngestHandlers(server, state)
        documents = await server.handlers["embed.documents"]({"texts": ["ab", "abc"]}, None)
        query = await server.handlers["embed.query"]({"text": "abcd"}, None)
        return state.adapter.calls, documents, query

    calls, documents, query = asyncio.run(run())
    assert documents == {"vectors": [[2.0, 1.0], [3.0, 1.0]], "model": "fake-embedding"}
    assert query == {"vector": [4.0, 1.0]}
    assert [call["kind"] for call in calls] == ["document", "query"]


# URL LM Studio untuk tes integrasi.
integrationUrl = os.environ.get("ARUNIKA_LMSTUDIO_URL", "http://127.0.0.1:505")


# Guide PDF eval dengan LM Studio yang berjalan.
@pytest.mark.integration
def testGuideForEvalPdfAgainstRunningLmStudio():
    document = extractAndChunk(str(evalFixtures / "featureImportanceGuidedRandomForest.pdf"), "pdf")
    texts = [chunk["text"] for chunk in document["chunks"]]

    # Menjalankan guide terhadap LM Studio.
    async def run():
        adapter = lmStudioAdapter(
            integrationUrl, "google/gemma-4-e2b", "text-embedding-nomic-embed-text-v1.5"
        )
        try:
            started = time.perf_counter()
            half = len(texts) // 2
            parts = [
                await guidePart(adapter, texts[:half], "en", isWholeSource=False),
                await guidePart(adapter, texts[half:], "en", isWholeSource=False),
            ]
            final = await guideCombine(adapter, parts, "id")
            return final, time.perf_counter() - started
        finally:
            await adapter.close()

    final, elapsed = asyncio.run(run())
    print(f"guide in {elapsed:.1f}s: {final}")
    assert 3 <= len(final["topics"]) <= 7
    assert final["summary"].count(".") >= 2
