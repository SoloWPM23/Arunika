# Kontrak adapter runtime model.
from typing import AsyncIterator, Literal, Protocol

from arunikaSidecar.rpcServer import rpcError

# Channel token dari chat streaming.
channelType = Literal["reasoning", "content"]
# Jenis teks untuk prefiks embedding.
embedKind = Literal["document", "query"]

# Kode JSON-RPC untuk error dari runtime.
runtimeErrorCode = -32001


# Membuat rpcError runtime dengan jenis tertentu.
def runtimeError(kind: str, message: str) -> rpcError:
    return rpcError(runtimeErrorCode, message, kind)


# Antarmuka yang harus dipenuhi adapter runtime.
class runtimeAdapter(Protocol):
    embeddingModel: str

    # Mengambil daftar model.
    async def listModels(self) -> list[dict]: ...

    # Menjalankan chat streaming.
    def chatStream(
        self, messages: list[dict], options: dict | None = None
    ) -> AsyncIterator[tuple[channelType, str]]: ...

    # Meminta jawaban JSON sesuai skema.
    async def chatJson(
        self, messages: list[dict], jsonSchema: dict, schemaName: str, options: dict | None = None
    ) -> dict: ...

    # Membuat embedding.
    async def embed(self, texts: list[str], kind: embedKind) -> list[list[float]]: ...
