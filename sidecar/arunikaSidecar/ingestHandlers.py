# Method RPC ingest: ekstraksi sumber, embedding, dan source guide.
import asyncio
from dataclasses import asdict

from arunikaSidecar.rpcServer import rpcError, rpcServer
from arunikaSidecar.runtimeConfig import runtimeState
from arunikaSidecar.sourceGuide import guideCombine, guidePart


# Menolak request yang parameter wajibnya kosong.
def requireParams(params: dict, *names: str) -> None:
    missing = [name for name in names if params.get(name) in (None, "", [])]
    if missing:
        raise rpcError(-32602, f"missing parameters: {', '.join(missing)}")


# Mengekstrak dokumen lalu memecahnya menjadi chunk.
def extractAndChunk(path: str, kind: str) -> dict:
    from arunikaSidecar.chunker import chunkMarkdown
    from arunikaSidecar.parsers import extractDocument

    document = extractDocument(path, kind)
    chunks = chunkMarkdown(document.markdown, document.pageMap)
    return {
        "markdown": document.markdown,
        "title": document.title,
        "pageCount": document.pageCount,
        "pageMap": document.pageMap,
        "chunks": [asdict(chunk) for chunk in chunks],
    }


# Mendaftarkan method ingest ke server RPC.
def registerIngestHandlers(server: rpcServer, state: runtimeState) -> None:
    # Handler source.extract yang berjalan di thread terpisah.
    async def sourceExtract(params: dict, context) -> dict:
        requireParams(params, "path", "kind")
        return await asyncio.to_thread(extractAndChunk, params["path"], params["kind"])

    # Handler embed.documents yang juga mengembalikan model yang membuat vektornya.
    async def embedDocuments(params: dict, context) -> dict:
        requireParams(params, "texts")
        adapter = state.requireAdapter()
        vectors = await adapter.embed(params["texts"], "document")
        return {"vectors": vectors, "model": adapter.embeddingModel}

    # Handler embed.query.
    async def embedQuery(params: dict, context) -> dict:
        requireParams(params, "text")
        vectors = await state.requireAdapter().embed([params["text"]], "query")
        return {"vector": vectors[0]}

    # Handler source.guidePart.
    async def sourceGuidePart(params: dict, context) -> dict:
        requireParams(params, "texts")
        return await guidePart(
            state.requireAdapter(),
            params["texts"],
            params.get("outputLanguage") or "en",
            bool(params.get("isWholeSource")),
        )

    # Handler source.guideCombine.
    async def sourceGuideCombine(params: dict, context) -> dict:
        requireParams(params, "parts")
        return await guideCombine(
            state.requireAdapter(), params["parts"], params.get("outputLanguage") or "en"
        )

    server.register("source.extract", sourceExtract)
    server.register("embed.documents", embedDocuments)
    server.register("embed.query", embedQuery)
    server.register("source.guidePart", sourceGuidePart)
    server.register("source.guideCombine", sourceGuideCombine)
