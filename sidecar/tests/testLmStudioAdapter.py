# Tes adapter LM Studio dengan transport HTTP tiruan.
import asyncio
import json
import os

import httpx
import pytest

from arunikaSidecar.lmStudioAdapter import lmStudioAdapter
from arunikaSidecar.rpcServer import rpcError

# Prefiks embedding nomic.
nomicPrefixes = {"document": "search_document: ", "query": "search_query: "}


# Membuat adapter dengan transport tiruan.
def makeAdapter(handler) -> lmStudioAdapter:
    return lmStudioAdapter(
        "http://127.0.0.1:505/",
        "google/gemma-4-e2b",
        "text-embedding-nomic-embed-text-v1.5",
        nomicPrefixes,
        transport=httpx.MockTransport(handler),
    )


# Menyusun body server-sent events.
def sse(*events: dict) -> bytes:
    lines = [f"data: {json.dumps(event)}\n\n" for event in events]
    return ("".join(lines) + "data: [DONE]\n\n").encode()


# Membuat event delta chat.
def delta(**fields) -> dict:
    return {"choices": [{"index": 0, "delta": fields}]}


# Chat streaming memisahkan reasoning dan konten.
def testChatStreamSeparatesReasoningAndContent():
    seen = {}

    # Mengembalikan stream reasoning dan konten.
    def handler(request: httpx.Request) -> httpx.Response:
        seen["body"] = json.loads(request.content)
        stream = sse(
            delta(role="assistant"),
            delta(reasoning_content="Looking at "),
            delta(reasoning_content="passage 1."),
            delta(content="SMOTE uses five "),
            delta(content="neighbors [1]."),
            {"choices": [], "usage": {"completion_tokens": 9}},
        )
        return httpx.Response(200, content=stream, headers={"content-type": "text/event-stream"})

    # Membaca seluruh stream.
    async def run():
        adapter = makeAdapter(handler)
        parts = [
            part
            async for part in adapter.chatStream(
                [{"role": "user", "content": "q"}], {"temperature": 0.2}
            )
        ]
        await adapter.close()
        return parts

    parts = asyncio.run(run())
    assert parts == [
        ("reasoning", "Looking at "),
        ("reasoning", "passage 1."),
        ("content", "SMOTE uses five "),
        ("content", "neighbors [1]."),
    ]
    assert seen["body"]["stream"] is True
    assert seen["body"]["model"] == "google/gemma-4-e2b"
    assert seen["body"]["temperature"] == 0.2


# Output JSON mengirim skema strict dan mem-parse konten.
def testChatJsonSendsStrictSchemaAndParsesContent():
    schema = {
        "type": "object",
        "properties": {"questions": {"type": "array"}},
        "required": ["questions"],
    }
    seen = {}

    # Mencatat body request dan mengembalikan konten JSON.
    def handler(request: httpx.Request) -> httpx.Response:
        seen["body"] = json.loads(request.content)
        message = {"role": "assistant", "content": '{"questions": ["a", "b"]}'}
        return httpx.Response(
            200, json={"choices": [{"message": message, "finish_reason": "stop"}]}
        )

    # Menjalankan chatJson.
    async def run():
        adapter = makeAdapter(handler)
        result = await adapter.chatJson([{"role": "user", "content": "q"}], schema, "suggestions")
        await adapter.close()
        return result

    assert asyncio.run(run()) == {"questions": ["a", "b"]}
    responseFormat = seen["body"]["response_format"]
    assert responseFormat["type"] == "json_schema"
    assert responseFormat["json_schema"] == {
        "name": "suggestions",
        "strict": True,
        "schema": schema,
    }
    assert "stream" not in seen["body"]


# Output JSON yang tidak valid ditolak.
def testChatJsonRejectsInvalidJson():
    # Mengembalikan konten yang bukan JSON.
    def handler(request: httpx.Request) -> httpx.Response:
        return httpx.Response(200, json={"choices": [{"message": {"content": "not json"}}]})

    # Menjalankan chatJson.
    async def run():
        adapter = makeAdapter(handler)
        try:
            await adapter.chatJson([], {"type": "object"}, "x")
        finally:
            await adapter.close()

    with pytest.raises(rpcError) as raised:
        asyncio.run(run())
    assert raised.value.kind == "invalidStructuredOutput"


# Embedding menambah prefiks per jenis dan menjaga urutan.
def testEmbedAddsPrefixPerKindAndKeepsOrder():
    seen = []

    # Mengembalikan vektor dengan urutan indeks terbalik.
    def handler(request: httpx.Request) -> httpx.Response:
        body = json.loads(request.content)
        seen.append(body)
        data = [{"index": i, "embedding": [float(i), 0.5]} for i in range(len(body["input"]))]
        return httpx.Response(200, json={"data": list(reversed(data))})

    # Menjalankan embed untuk kedua jenis.
    async def run():
        adapter = makeAdapter(handler)
        documents = await adapter.embed(["alpha", "beta"], "document")
        query = await adapter.embed(["how many"], "query")
        await adapter.close()
        return documents, query

    documents, query = asyncio.run(run())
    assert documents == [[0.0, 0.5], [1.0, 0.5]]
    assert query == [[0.0, 0.5]]
    assert seen[0]["input"] == ["search_document: alpha", "search_document: beta"]
    assert seen[1]["input"] == ["search_query: how many"]
    assert seen[0]["model"] == "text-embedding-nomic-embed-text-v1.5"


# Embedding tanpa prefiks mengirim teks apa adanya.
def testEmbedWithoutPrefixesSendsTextAsIs():
    seen = []

    # Mencatat input embedding.
    def handler(request: httpx.Request) -> httpx.Response:
        seen.append(json.loads(request.content))
        return httpx.Response(200, json={"data": [{"index": 0, "embedding": [1.0]}]})

    # Menjalankan embed.
    async def run():
        adapter = lmStudioAdapter(
            "http://x", "chat", "bge", None, transport=httpx.MockTransport(handler)
        )
        await adapter.embed(["alpha"], "document")
        await adapter.close()

    asyncio.run(run())
    assert seen[0]["input"] == ["alpha"]


# Status HTTP gagal dipetakan ke jenis error.
@pytest.mark.parametrize(
    ("status", "body", "kind"),
    [
        (
            400,
            {"error": {"message": "Trying to keep 9000 tokens when context length is 8192"}},
            "contextOverflow",
        ),
        (404, {"error": {"message": "Model not found"}}, "modelNotLoaded"),
        (500, {"error": "boom"}, "internal"),
    ],
)
def testHttpErrorsMapToKinds(status, body, kind):
    # Mengembalikan status dan body yang diuji.
    def handler(request: httpx.Request) -> httpx.Response:
        return httpx.Response(status, json=body)

    # Menjalankan embed.
    async def run():
        adapter = makeAdapter(handler)
        try:
            await adapter.embed(["x"], "query")
        finally:
            await adapter.close()

    with pytest.raises(rpcError) as raised:
        asyncio.run(run())
    assert raised.value.kind == kind


# Server yang tidak terjangkau berarti runtimeUnavailable.
def testUnreachableServerIsRuntimeUnavailable():
    # Melempar error koneksi.
    def handler(request: httpx.Request) -> httpx.Response:
        raise httpx.ConnectError("connection refused", request=request)

    # Membaca chat stream.
    async def run():
        adapter = makeAdapter(handler)
        try:
            return [part async for part in adapter.chatStream([{"role": "user", "content": "q"}])]
        finally:
            await adapter.close()

    with pytest.raises(rpcError) as raised:
        asyncio.run(run())
    assert raised.value.kind == "runtimeUnavailable"


# Stream yang mengirim satu token lalu terputus.
class brokenStream(httpx.AsyncByteStream):
    # Mengirim satu event lalu melempar error koneksi.
    async def __aiter__(self):
        yield b'data: {"choices":[{"delta":{"content":"Partial"}}]}\n\n'
        raise httpx.ReadError("connection closed")


# Koneksi terputus di tengah stream berarti runtimeUnavailable.
def testConnectionLostMidStreamIsRuntimeUnavailable():
    # Mengembalikan stream yang terputus.
    def handler(request: httpx.Request) -> httpx.Response:
        return httpx.Response(200, stream=brokenStream())

    received = []

    # Membaca stream sampai error.
    async def run():
        adapter = makeAdapter(handler)
        try:
            async for part in adapter.chatStream([{"role": "user", "content": "q"}]):
                received.append(part)
        finally:
            await adapter.close()

    with pytest.raises(rpcError) as raised:
        asyncio.run(run())
    assert raised.value.kind == "runtimeUnavailable"
    assert received == [("content", "Partial")]


# Adapter mengabaikan pengaturan proxy dari environment.
def testIgnoresProxySettingsFromEnvironment(monkeypatch):
    monkeypatch.setenv("HTTP_PROXY", "http://proxy.example:8080")
    adapter = lmStudioAdapter("http://127.0.0.1:505", "chat", "embed")
    assert adapter.client.trust_env is False
    asyncio.run(adapter.close())


# URL LM Studio untuk tes integrasi.
integrationUrl = os.environ.get("ARUNIKA_LMSTUDIO_URL", "http://127.0.0.1:505")


# Adapter terhadap LM Studio yang berjalan.
@pytest.mark.integration
def testAgainstRunningLmStudio():
    # Menjalankan daftar model, chat, dan embedding.
    async def run():
        adapter = lmStudioAdapter(
            integrationUrl,
            "google/gemma-4-e2b",
            "text-embedding-nomic-embed-text-v1.5",
            nomicPrefixes,
        )
        try:
            models = await adapter.listModels()
            messages = [{"role": "user", "content": "Reply with the single word: ready"}]
            parts = [
                part
                async for part in adapter.chatStream(
                    messages, {"max_tokens": 400, "temperature": 0}
                )
            ]
            schema = {
                "type": "object",
                "properties": {"answer": {"type": "string"}},
                "required": ["answer"],
                "additionalProperties": False,
            }
            structured = await adapter.chatJson(messages, schema, "reply", {"max_tokens": 100})
            vectors = await adapter.embed(["SMOTE uses five nearest neighbors."], "document")
            return models, parts, structured, vectors
        finally:
            await adapter.close()

    models, parts, structured, vectors = asyncio.run(run())
    assert any(model["type"] == "embedding" for model in models)
    assert any(channel == "content" for channel, _ in parts)
    assert "ready" in "".join(text for channel, text in parts if channel == "content").lower()
    assert isinstance(structured["answer"], str)
    assert len(vectors) == 1 and len(vectors[0]) == 768
