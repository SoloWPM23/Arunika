import asyncio
import json
import os

import httpx
import pytest

from arunikaSidecar.lmStudioAdapter import lmStudioAdapter
from arunikaSidecar.rpcServer import rpcError

nomicPrefixes = {"document": "search_document: ", "query": "search_query: "}


def makeAdapter(handler) -> lmStudioAdapter:
    return lmStudioAdapter(
        "http://127.0.0.1:505/",
        "google/gemma-4-e2b",
        "text-embedding-nomic-embed-text-v1.5",
        nomicPrefixes,
        transport=httpx.MockTransport(handler),
    )


def sse(*events: dict) -> bytes:
    lines = [f"data: {json.dumps(event)}\n\n" for event in events]
    return ("".join(lines) + "data: [DONE]\n\n").encode()


def delta(**fields) -> dict:
    return {"choices": [{"index": 0, "delta": fields}]}


def testChatStreamSeparatesReasoningAndContent():
    seen = {}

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


def testChatJsonSendsStrictSchemaAndParsesContent():
    schema = {
        "type": "object",
        "properties": {"questions": {"type": "array"}},
        "required": ["questions"],
    }
    seen = {}

    def handler(request: httpx.Request) -> httpx.Response:
        seen["body"] = json.loads(request.content)
        message = {"role": "assistant", "content": '{"questions": ["a", "b"]}'}
        return httpx.Response(
            200, json={"choices": [{"message": message, "finish_reason": "stop"}]}
        )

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


def testChatJsonRejectsInvalidJson():
    def handler(request: httpx.Request) -> httpx.Response:
        return httpx.Response(200, json={"choices": [{"message": {"content": "not json"}}]})

    async def run():
        adapter = makeAdapter(handler)
        try:
            await adapter.chatJson([], {"type": "object"}, "x")
        finally:
            await adapter.close()

    with pytest.raises(rpcError) as raised:
        asyncio.run(run())
    assert raised.value.kind == "invalidStructuredOutput"


def testEmbedAddsPrefixPerKindAndKeepsOrder():
    seen = []

    def handler(request: httpx.Request) -> httpx.Response:
        body = json.loads(request.content)
        seen.append(body)
        data = [{"index": i, "embedding": [float(i), 0.5]} for i in range(len(body["input"]))]
        return httpx.Response(200, json={"data": list(reversed(data))})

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


def testEmbedWithoutPrefixesSendsTextAsIs():
    seen = []

    def handler(request: httpx.Request) -> httpx.Response:
        seen.append(json.loads(request.content))
        return httpx.Response(200, json={"data": [{"index": 0, "embedding": [1.0]}]})

    async def run():
        adapter = lmStudioAdapter(
            "http://x", "chat", "bge", None, transport=httpx.MockTransport(handler)
        )
        await adapter.embed(["alpha"], "document")
        await adapter.close()

    asyncio.run(run())
    assert seen[0]["input"] == ["alpha"]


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
    def handler(request: httpx.Request) -> httpx.Response:
        return httpx.Response(status, json=body)

    async def run():
        adapter = makeAdapter(handler)
        try:
            await adapter.embed(["x"], "query")
        finally:
            await adapter.close()

    with pytest.raises(rpcError) as raised:
        asyncio.run(run())
    assert raised.value.kind == kind


def testUnreachableServerIsRuntimeUnavailable():
    def handler(request: httpx.Request) -> httpx.Response:
        raise httpx.ConnectError("connection refused", request=request)

    async def run():
        adapter = makeAdapter(handler)
        try:
            return [part async for part in adapter.chatStream([{"role": "user", "content": "q"}])]
        finally:
            await adapter.close()

    with pytest.raises(rpcError) as raised:
        asyncio.run(run())
    assert raised.value.kind == "runtimeUnavailable"


class brokenStream(httpx.AsyncByteStream):
    """Mengirim satu token, lalu koneksi terputus (misalnya server LM Studio dimatikan)."""

    async def __aiter__(self):
        yield b'data: {"choices":[{"delta":{"content":"Partial"}}]}\n\n'
        raise httpx.ReadError("connection closed")


def testConnectionLostMidStreamIsRuntimeUnavailable():
    def handler(request: httpx.Request) -> httpx.Response:
        return httpx.Response(200, stream=brokenStream())

    received = []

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


def testIgnoresProxySettingsFromEnvironment(monkeypatch):
    # NFR-SEC-01: koneksi hanya boleh langsung ke URL runtime, tidak lewat proxy sistem.
    monkeypatch.setenv("HTTP_PROXY", "http://proxy.example:8080")
    adapter = lmStudioAdapter("http://127.0.0.1:505", "chat", "embed")
    assert adapter.client.trust_env is False
    asyncio.run(adapter.close())


integrationUrl = os.environ.get("ARUNIKA_LMSTUDIO_URL", "http://127.0.0.1:505")


@pytest.mark.integration
def testAgainstRunningLmStudio():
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
