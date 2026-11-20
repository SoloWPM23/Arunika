"""Method JSON-RPC untuk ingest (Architecture.md 5.2): ekstraksi, embedding, dan source guide."""

import asyncio
from dataclasses import asdict

from arunikaSidecar.rpcServer import rpcError, rpcServer
from arunikaSidecar.runtimeConfig import runtimeState
from arunikaSidecar.sourceGuide import guideCombine, guidePart


def requireParams(params: dict, *names: str) -> None:
    missing = [name for name in names if params.get(name) in (None, "", [])]
    if missing:
        raise rpcError(-32602, f"missing parameters: {', '.join(missing)}")


def extractAndChunk(path: str, kind: str) -> dict:
    # Parser dan tokenizer diimpor saat pertama dipakai: impornya berat, dan harus terjadi
    # setelah stdout dialihkan ke stderr (Architecture.md 5.1).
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


def registerIngestHandlers(server: rpcServer, state: runtimeState) -> None:
    async def sourceExtract(params: dict, context) -> dict:
        requireParams(params, "path", "kind")
        # Parsing berjalan di thread lain agar ping dan chat tetap dijawab
        # selama file besar diproses.
        return await asyncio.to_thread(extractAndChunk, params["path"], params["kind"])

    async def embedDocuments(params: dict, context) -> dict:
        requireParams(params, "texts")
        vectors = await state.requireAdapter().embed(params["texts"], "document")
        return {"vectors": vectors}

    async def embedQuery(params: dict, context) -> dict:
        requireParams(params, "text")
        vectors = await state.requireAdapter().embed([params["text"]], "query")
        return {"vector": vectors[0]}

    async def sourceGuidePart(params: dict, context) -> dict:
        requireParams(params, "texts")
        return await guidePart(
            state.requireAdapter(),
            params["texts"],
            params.get("outputLanguage") or "en",
            bool(params.get("isWholeSource")),
        )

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
