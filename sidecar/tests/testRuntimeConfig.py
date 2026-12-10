# Tes method config.update dan state runtime.
import asyncio

from arunikaSidecar.rpcServer import rpcError
from arunikaSidecar.runtimeConfig import runtimeState
from testRpcServer import serveMessages


# config.update menerima konfigurasi lengkap dan menolak field yang kosong.
def testConfigUpdateAcceptsFullConfigAndRejectsMissingFields():
    params = {
        "baseUrl": "http://127.0.0.1:505",
        "chatModel": "google/gemma-4-e2b",
        "embeddingModel": "text-embedding-nomic-embed-text-v1.5",
        "contextWindow": 8192,
        "embeddingPrefixes": {"document": "search_document: ", "query": "search_query: "},
    }
    responses = serveMessages(
        [
            {"jsonrpc": "2.0", "id": 1, "method": "config.update", "params": params},
            {"jsonrpc": "2.0", "id": 2, "method": "config.update", "params": {"baseUrl": "x"}},
        ]
    )
    byId = {response["id"]: response for response in responses}
    assert byId[1]["result"] == "ok"
    assert byId[2]["error"]["code"] == -32602
    assert "chatModel" in byId[2]["error"]["message"]


# Runtime yang belum dikonfigurasi berstatus tidak tersedia.
def testUnconfiguredRuntimeIsUnavailable():
    try:
        runtimeState().requireAdapter()
    except rpcError as error:
        assert error.kind == "runtimeUnavailable"
    else:
        raise AssertionError("expected runtimeUnavailable")


# config.update mengganti dan menutup adapter lama.
def testConfigUpdateReplacesAndClosesPreviousAdapter():
    from arunikaSidecar.rpcServer import rpcServer
    from arunikaSidecar.runtimeConfig import registerRuntimeHandlers

    # Menjalankan dua config.update berturut-turut.
    async def run():
        server = rpcServer(lambda data: None)
        state = runtimeState()
        registerRuntimeHandlers(server, state)
        handler = server.handlers["config.update"]
        base = {"chatModel": "a", "embeddingModel": "b", "contextWindow": 16384}
        await handler({"baseUrl": "http://127.0.0.1:1", **base}, None)
        first = state.adapter
        await handler({"baseUrl": "http://127.0.0.1:2", **base}, None)
        assert first.client.is_closed
        assert state.adapter.baseUrl == "http://127.0.0.1:2"
        assert state.contextWindow == 16384
        await state.adapter.close()

    asyncio.run(run())
