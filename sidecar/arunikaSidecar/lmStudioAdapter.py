# Adapter runtime untuk LM Studio lewat endpoint yang kompatibel dengan OpenAI.
import json
from typing import AsyncIterator

import httpx

from arunikaSidecar.runtimeAdapter import channelType, embedKind, runtimeError

# Batas waktu HTTP: lama untuk jawaban model, singkat untuk koneksi.
defaultTimeout = httpx.Timeout(300.0, connect=5.0)


# Klien LM Studio untuk daftar model, chat, output JSON, dan embedding.
class lmStudioAdapter:
    # Membuat klien HTTP yang mengabaikan proxy dari environment.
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
        self.client = httpx.AsyncClient(
            base_url=self.baseUrl, timeout=defaultTimeout, transport=transport, trust_env=False
        )

    # Menutup klien HTTP.
    async def close(self) -> None:
        await self.client.aclose()

    # Mengubah respons HTTP gagal menjadi runtimeError dengan jenis yang sesuai.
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

    # Mengirim request HTTP dan memetakan error koneksi dan HTTP.
    async def request(self, method: str, path: str, **kwargs) -> httpx.Response:
        try:
            response = await self.client.request(method, path, **kwargs)
        except httpx.TransportError as error:
            raise runtimeError("runtimeUnavailable", f"LM Studio is not reachable: {error}")
        await response.aread()
        self.raiseFor(response)
        return response

    # Mengambil daftar model dari LM Studio.
    async def listModels(self) -> list[dict]:
        response = await self.request("GET", "/api/v1/models")
        return response.json().get("models", [])

    # Menjalankan chat streaming dan menghasilkan pasangan channel dan teks.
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

    # Meminta jawaban JSON sesuai skema strict dan mem-parse hasilnya.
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

    # Membuat embedding dengan prefiks sesuai jenis teks.
    async def embed(self, texts: list[str], kind: embedKind) -> list[list[float]]:
        prefix = self.embeddingPrefixes.get(kind, "")
        body = {"model": self.embeddingModel, "input": [prefix + text for text in texts]}
        response = await self.request("POST", "/v1/embeddings", json=body)
        items = sorted(response.json()["data"], key=lambda item: item["index"])
        return [item["embedding"] for item in items]
