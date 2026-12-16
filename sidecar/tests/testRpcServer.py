# Tes server JSON-RPC: framing, dispatch, pembatalan, dan shutdown.
import asyncio
import json
import time

from arunikaSidecar.main import registerCoreHandlers
from arunikaSidecar.rpcServer import encodeMessage, readMessage, rpcServer
from rpcTestUtils import byId, collectMessages


# Menjalankan server dengan input mentah dan mengembalikan pesan output.
def serveRaw(rawInput: bytes, extraHandlers: dict | None = None) -> list[dict]:
    # Menjalankan server sampai input habis.
    async def run() -> bytes:
        output = bytearray()
        server = rpcServer(output.extend)
        registerCoreHandlers(server)
        for name, handler in (extraHandlers or {}).items():
            server.register(name, handler)
        reader = asyncio.StreamReader()
        reader.feed_data(rawInput)
        reader.feed_eof()
        await server.serve(reader)
        return bytes(output)

    return collectMessages(asyncio.run(run()))


# Menjalankan server dengan daftar pesan.
def serveMessages(messages: list[dict], extraHandlers: dict | None = None) -> list[dict]:
    return serveRaw(b"".join(encodeMessage(m) for m in messages), extraHandlers)


# Content-Length menghitung byte, bukan karakter.
def testEncodeCountsBytesNotCharacters():
    encoded = encodeMessage({"text": "é∑ kuantisasi"})
    header, _, body = encoded.partition(b"\r\n\r\n")
    assert header == b"Content-Length: " + str(len(body)).encode()
    assert len(body) > len(json.dumps({"text": "é∑ kuantisasi"}, ensure_ascii=False))


# readMessage menangani body besar.
def testReadMessageHandlesLargeBody():
    text = "Kuantisasi é∑ " * 150_000

    # Membaca satu pesan besar.
    async def run() -> str:
        reader = asyncio.StreamReader()
        data = encodeMessage({"text": text})
        for start in range(0, len(data), 65_536):
            reader.feed_data(data[start : start + 65_536])
        reader.feed_eof()
        return json.loads(await readMessage(reader))["text"]

    assert asyncio.run(run()) == text


# initialize mengembalikan versi.
def testInitializeReturnsVersion():
    responses = byId(serveMessages([{"jsonrpc": "2.0", "id": 1, "method": "initialize"}]))
    assert responses[1]["result"] == {
        "sidecarVersion": "1.0.0",
        "protocolVersion": 1,
        "capabilities": [],
    }


# Method tidak dikenal mengembalikan method not found.
def testUnknownMethodReturnsMethodNotFound():
    responses = byId(serveMessages([{"jsonrpc": "2.0", "id": 7, "method": "does.notExist"}]))
    assert responses[7]["error"]["code"] == -32601
    assert responses[7]["error"]["data"]["kind"] == "internal"


# cancel menghentikan request yang sedang berjalan.
def testCancelStopsRunningRequest():
    # Handler lambat yang menunggu dibatalkan.
    async def slowHandler(params, context):
        await asyncio.sleep(30)
        return "late"

    started = time.monotonic()
    responses = byId(
        serveMessages(
            [
                {"jsonrpc": "2.0", "id": 1, "method": "test.slow"},
                {"jsonrpc": "2.0", "id": 2, "method": "cancel", "params": {"targetId": 1}},
            ],
            {"test.slow": slowHandler},
        )
    )
    assert time.monotonic() - started < 5
    assert responses[1]["error"]["data"]["kind"] == "cancelled"
    assert responses[2]["result"] == "ok"


# shutdown menjawab lalu berhenti.
def testShutdownRespondsAndStops():
    responses = byId(
        serveMessages(
            [
                {"jsonrpc": "2.0", "id": 1, "method": "shutdown"},
                {"jsonrpc": "2.0", "id": 2, "method": "ping"},
            ]
        )
    )
    assert responses[1]["result"] == "ok"
    assert 2 not in responses


# JSON rusak mengembalikan parse error.
def testMalformedJsonReturnsParseError():
    raw = b"Content-Length: 5\r\n\r\n{bad}" + encodeMessage(
        {"jsonrpc": "2.0", "id": 3, "method": "ping"}
    )
    responses = byId(serveRaw(raw))
    assert responses[None]["error"]["code"] == -32700
    assert responses[3]["result"] == "ok"


# Notifikasi sampai ke output.
def testNotificationReachesOutput():
    # Handler yang mengirim notifikasi.
    async def chattyHandler(params, context):
        await context.notify("progress", {"requestId": context.requestId, "value": 0.5})
        return "done"

    messages = serveMessages(
        [{"jsonrpc": "2.0", "id": 4, "method": "test.chatty"}], {"test.chatty": chattyHandler}
    )
    assert messages[0] == {
        "jsonrpc": "2.0",
        "method": "progress",
        "params": {"requestId": 4, "value": 0.5},
    }
    assert messages[1]["result"] == "done"
