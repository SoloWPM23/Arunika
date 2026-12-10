# Server JSON-RPC 2.0 dengan framing Content-Length.
import asyncio
import json
from typing import Any, Awaitable, Callable


# Error RPC dengan kode, pesan, dan jenis untuk UI.
class rpcError(Exception):
    # Menyimpan kode, pesan, dan jenis error.
    def __init__(self, code: int, message: str, kind: str = "internal"):
        super().__init__(message)
        self.code = code
        self.message = message
        self.kind = kind


# Mengubah payload menjadi pesan berframing Content-Length.
def encodeMessage(payload: dict) -> bytes:
    body = json.dumps(payload, ensure_ascii=False).encode("utf-8")
    return b"Content-Length: " + str(len(body)).encode("ascii") + b"\r\n\r\n" + body


# Membaca satu body pesan, atau None jika stream berakhir.
async def readMessage(reader: asyncio.StreamReader) -> bytes | None:
    contentLength = None
    while True:
        line = await reader.readline()
        if not line:
            return None
        if line in (b"\r\n", b"\n"):
            break
        name, _, value = line.decode("ascii").partition(":")
        if name.strip().lower() == "content-length":
            contentLength = int(value.strip())
    if contentLength is None:
        raise rpcError(-32700, "missing Content-Length header")
    return await reader.readexactly(contentLength)


# Menyusun respons error JSON-RPC.
def errorResponse(requestId: Any, error: rpcError) -> dict:
    return {
        "jsonrpc": "2.0",
        "id": requestId,
        "error": {"code": error.code, "message": error.message, "data": {"kind": error.kind}},
    }


# Konteks satu request untuk mengirim notifikasi.
class rpcContext:
    # Menyimpan server dan id request.
    def __init__(self, server: "rpcServer", requestId: Any):
        self.server = server
        self.requestId = requestId

    # Mengirim notifikasi ke Rust.
    async def notify(self, method: str, params: dict) -> None:
        await self.server.send({"jsonrpc": "2.0", "method": method, "params": params})


# Tipe handler method RPC.
handlerType = Callable[[dict, rpcContext], Awaitable[Any]]


# Server yang menjalankan handler secara bersamaan dan mendukung pembatalan.
class rpcServer:
    # Menyiapkan penulis, tabel handler, dan method cancel.
    def __init__(self, writeBytes: Callable[[bytes], None]):
        self.writeBytes = writeBytes
        self.handlers: dict[str, handlerType] = {}
        self.handlerTasks: dict[Any, asyncio.Future] = {}
        self.dispatchTasks: set[asyncio.Task] = set()
        self.writeLock = asyncio.Lock()
        self.register("cancel", self.handleCancel)

    # Mendaftarkan handler untuk satu method.
    def register(self, method: str, handler: handlerType) -> None:
        self.handlers[method] = handler

    # Menulis satu pesan secara berurutan.
    async def send(self, payload: dict) -> None:
        async with self.writeLock:
            self.writeBytes(encodeMessage(payload))

    # Membatalkan request yang sedang berjalan.
    async def handleCancel(self, params: dict, context: rpcContext) -> str:
        task = self.handlerTasks.get(params.get("targetId"))
        if task is not None:
            task.cancel()
        return "ok"

    # Menjalankan satu request dan mengirim hasil atau error-nya.
    async def dispatch(self, message: dict) -> None:
        requestId = message.get("id")
        handler = self.handlers.get(message.get("method"))
        if handler is None:
            response = errorResponse(
                requestId, rpcError(-32601, f"method not found: {message.get('method')}")
            )
        else:
            handlerTask = asyncio.ensure_future(
                handler(message.get("params") or {}, rpcContext(self, requestId))
            )
            if requestId is not None:
                self.handlerTasks[requestId] = handlerTask
            try:
                response = {"jsonrpc": "2.0", "id": requestId, "result": await handlerTask}
            except asyncio.CancelledError:
                cancelled = rpcError(-32800, "request cancelled", "cancelled")
                response = errorResponse(requestId, cancelled)
            except rpcError as error:
                response = errorResponse(requestId, error)
            except Exception as error:
                response = errorResponse(requestId, rpcError(-32603, str(error)))
            finally:
                self.handlerTasks.pop(requestId, None)
        if requestId is not None:
            await self.send(response)

    # Menunggu semua request yang sedang berjalan.
    async def drain(self) -> None:
        if self.dispatchTasks:
            await asyncio.gather(*list(self.dispatchTasks), return_exceptions=True)

    # Membaca pesan sampai stream berakhir atau ada perintah shutdown.
    async def serve(self, reader: asyncio.StreamReader) -> None:
        while True:
            try:
                body = await readMessage(reader)
            except (asyncio.IncompleteReadError, rpcError, ValueError):
                break
            if body is None:
                break
            try:
                message = json.loads(body.decode("utf-8"))
            except (UnicodeDecodeError, json.JSONDecodeError):
                await self.send(errorResponse(None, rpcError(-32700, "parse error")))
                continue
            if not isinstance(message, dict):
                await self.send(errorResponse(None, rpcError(-32600, "invalid request")))
                continue
            if message.get("method") == "shutdown":
                for task in list(self.handlerTasks.values()):
                    task.cancel()
                await self.drain()
                await self.send({"jsonrpc": "2.0", "id": message.get("id"), "result": "ok"})
                return
            dispatchTask = asyncio.ensure_future(self.dispatch(message))
            self.dispatchTasks.add(dispatchTask)
            dispatchTask.add_done_callback(self.dispatchTasks.discard)
        await self.drain()
