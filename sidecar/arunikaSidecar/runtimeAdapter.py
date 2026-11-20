"""Kontrak adapter runtime model (Architecture.md bagian 9). v1 hanya punya lmStudioAdapter."""

from typing import AsyncIterator, Literal, Protocol

from arunikaSidecar.rpcServer import rpcError

channelType = Literal["reasoning", "content"]
embedKind = Literal["document", "query"]

# Kode JSON-RPC untuk error dari runtime; jenisnya dibedakan lewat data.kind (Architecture.md 5.4).
runtimeErrorCode = -32001


def runtimeError(kind: str, message: str) -> rpcError:
    return rpcError(runtimeErrorCode, message, kind)


class runtimeAdapter(Protocol):
    async def listModels(self) -> list[dict]: ...

    def chatStream(
        self, messages: list[dict], options: dict | None = None
    ) -> AsyncIterator[tuple[channelType, str]]: ...

    async def chatJson(
        self, messages: list[dict], jsonSchema: dict, schemaName: str, options: dict | None = None
    ) -> dict: ...

    async def embed(self, texts: list[str], kind: embedKind) -> list[list[float]]: ...
