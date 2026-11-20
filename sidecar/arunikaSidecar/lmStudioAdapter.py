"""Adapter LM Studio lewat endpoint OpenAI-compatible (hasil verifikasi di SRS bagian 4.1).

- Chat di-stream; `reasoning_content` dan `content` dikirim sebagai channel terpisah.
- Output terstruktur memakai `response_format: json_schema` (strict).
- Embedding diberi prefiks per model, misalnya `search_document: ` untuk nomic.
"""

import json
from typing import AsyncIterator

import httpx

from arunikaSidecar.runtimeAdapter import channelType, embedKind, runtimeError

# Model besar bisa butuh waktu lama untuk dimuat (JIT) dan menjawab; koneksi tetap dibatasi.
defaultTimeout = httpx.Timeout(300.0, connect=5.0)


class lmStudioAdapter:
    def __init__(
        self,
        baseUrl: str,
        chatModel: str,
        embeddingModel: str,
        embeddingPrefixes: dict | None = None,
        transport: httpx.AsyncBaseTransport | None = None,
    ):
        self.baseUrl = baseUrl.rstrip("/")
        self.chatModel = chatModel
        self.embeddingModel = embeddingModel
        self.embeddingPrefixes = embeddingPrefixes or {}
        # trust_env=False: proxy dari environment diabaikan, koneksi hanya ke URL runtime
        # (NFR-SEC-01).
        self.client = httpx.AsyncClient(
            base_url=self.baseUrl, timeout=defaultTimeout, transport=transport, trust_env=False
        )

    async def close(self) -> None:
        await self.client.aclose()

    @staticmethod
    def raiseFor(response: httpx.Response) -> None:
        if response.status_code < 400:
            return
        try:
            message = response.json().get("error", {})
            message = message.get("message", "") if isinstance(message, dict) else str(message)
        except (ValueError, AttributeError):
            message = response.text
        lowered = message.lower()
        if "context" in lowered and ("length" in lowered or "overflow" in lowered):
            raise runtimeError("contextOverflow", message)
        if response.status_code == 404 or "not found" in lowered or "not loaded" in lowered:
            raise runtimeError("modelNotLoaded", message or f"HTTP {response.status_code}")
        raise runtimeError("internal", message or f"HTTP {response.status_code}")

    async def request(self, method: str, path: str, **kwargs) -> httpx.Response:
        try:
            response = await self.client.request(method, path, **kwargs)
        except httpx.TransportError as error:
            raise runtimeError("runtimeUnavailable", f"LM Studio is not reachable: {error}")
        await response.aread()
        self.raiseFor(response)
        return response

    async def listModels(self) -> list[dict]:
        response = await self.request("GET", "/api/v1/models")
        return response.json().get("models", [])

    async def chatStream(
        self, messages: list[dict], options: dict | None = None
    ) -> AsyncIterator[tuple[channelType, str]]:
        body = {"model": self.chatModel, "messages": messages, "stream": True, **(options or {})}
        try:
            async with self.client.stream("POST", "/v1/chat/completions", json=body) as response:
                if response.status_code >= 400:
                    await response.aread()
                    self.raiseFor(response)
                async for line in response.aiter_lines():
                    if not line.startswith("data:"):
                        continue
                    data = line[5:].strip()
                    if data == "[DONE]":
                        return
                    event = json.loads(data)
                    for choice in event.get("choices", []):
                        delta = choice.get("delta") or {}
                        if delta.get("reasoning_content"):
                            yield "reasoning", delta["reasoning_content"]
                        if delta.get("content"):
                            yield "content", delta["content"]
        except httpx.TransportError as error:
            raise runtimeError("runtimeUnavailable", f"LM Studio is not reachable: {error}")

    async def chatJson(
        self, messages: list[dict], jsonSchema: dict, schemaName: str, options: dict | None = None
    ) -> dict:
        body = {
            "model": self.chatModel,
            "messages": messages,
            "response_format": {
                "type": "json_schema",
                "json_schema": {"name": schemaName, "strict": True, "schema": jsonSchema},
            },
            **(options or {}),
        }
        response = await self.request("POST", "/v1/chat/completions", json=body)
        content = response.json()["choices"][0]["message"].get("content") or ""
        try:
            parsed = json.loads(content)
        except json.JSONDecodeError as error:
            raise runtimeError("invalidStructuredOutput", f"model returned invalid JSON: {error}")
        if not isinstance(parsed, dict):
            raise runtimeError(
                "invalidStructuredOutput", "model returned JSON that is not an object"
            )
        return parsed

    async def embed(self, texts: list[str], kind: embedKind) -> list[list[float]]:
        prefix = self.embeddingPrefixes.get(kind, "")
        body = {"model": self.embeddingModel, "input": [prefix + text for text in texts]}
        response = await self.request("POST", "/v1/embeddings", json=body)
        items = sorted(response.json()["data"], key=lambda item: item["index"])
        return [item["embedding"] for item in items]
