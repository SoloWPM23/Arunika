# Titik masuk sidecar: server JSON-RPC lewat stdio.
import asyncio
import multiprocessing
import os
import sys
import threading
from typing import Callable

from arunikaSidecar import __version__
from arunikaSidecar.rpcServer import rpcServer
from arunikaSidecar.chat import registerChatHandlers
from arunikaSidecar.ingestHandlers import registerIngestHandlers
from arunikaSidecar.reranker import registerRerankHandlers
from arunikaSidecar.runtimeConfig import registerRuntimeHandlers, runtimeState
from arunikaSidecar.studio import registerStudioHandlers

# Versi protokol RPC antara Rust dan sidecar.
protocolVersion = 1


# Menyimpan stdout asli untuk RPC lalu mengarahkan stdout ke stderr.
def redirectStdout() -> int:
    sys.stdout.flush()
    rpcFd = os.dup(1)
    os.dup2(2, 1)
    if sys.platform == "win32":
        import msvcrt

        msvcrt.setmode(rpcFd, os.O_BINARY)
    return rpcFd


# Membuat fungsi penulis byte ke descriptor RPC.
def makeWriter(fd: int) -> Callable[[bytes], None]:
    # Menulis seluruh data ke descriptor.
    def writeAll(data: bytes) -> None:
        view = memoryview(data)
        while view:
            written = os.write(fd, view)
            view = view[written:]

    return writeAll


# Mendaftarkan method inti dan semua handler sidecar.
def registerCoreHandlers(server: rpcServer) -> None:
    # Handler initialize yang melaporkan versi sidecar dan protokol.
    async def initialize(params: dict, context) -> dict:
        return {
            "sidecarVersion": __version__,
            "protocolVersion": protocolVersion,
            "capabilities": [],
        }

    # Handler ping.
    async def ping(params: dict, context) -> str:
        return "ok"

    server.register("initialize", initialize)
    server.register("ping", ping)
    state = runtimeState()
    registerRuntimeHandlers(server, state)
    registerIngestHandlers(server, state)
    registerChatHandlers(server, state)
    registerStudioHandlers(server, state)
    registerRerankHandlers(server)


# Menjalankan server RPC dengan stdin sebagai sumber pesan.
async def serveStdio(rpcFd: int, registerExtra: Callable[[rpcServer], None] | None) -> None:
    loop = asyncio.get_running_loop()
    reader = asyncio.StreamReader()

    # Membaca stdin di thread terpisah dan meneruskannya ke stream reader.
    def pumpStdin() -> None:
        stdinFd = sys.stdin.fileno()
        while True:
            chunk = os.read(stdinFd, 65_536)
            if not chunk:
                loop.call_soon_threadsafe(reader.feed_eof)
                return
            loop.call_soon_threadsafe(reader.feed_data, chunk)

    threading.Thread(target=pumpStdin, daemon=True).start()
    server = rpcServer(makeWriter(rpcFd))
    registerCoreHandlers(server)
    if registerExtra is not None:
        registerExtra(server)
    await server.serve(reader)


# Meminta Windows tidak menjalankan sidecar dalam mode hemat daya yang memperlambat CPU.
def disablePowerThrottling() -> bool:
    if sys.platform != "win32":
        return False
    import ctypes
    from ctypes import wintypes

    # Struktur PROCESS_POWER_THROTTLING_STATE untuk SetProcessInformation.
    class throttlingState(ctypes.Structure):
        _fields_ = [
            ("Version", wintypes.ULONG),
            ("ControlMask", wintypes.ULONG),
            ("StateMask", wintypes.ULONG),
        ]

    kernel32 = ctypes.WinDLL("kernel32")
    kernel32.GetCurrentProcess.restype = wintypes.HANDLE
    setInfo = kernel32.SetProcessInformation
    setInfo.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p, wintypes.DWORD]
    state = throttlingState(1, 1, 0)
    process = kernel32.GetCurrentProcess()
    return bool(setInfo(process, 4, ctypes.byref(state), ctypes.sizeof(state)))


# Mengalihkan stdout lalu menjalankan server RPC.
def runServer(registerExtra: Callable[[rpcServer], None] | None = None) -> None:
    rpcFd = redirectStdout()
    asyncio.run(serveStdio(rpcFd, registerExtra))


# Fungsi utama sidecar, aman untuk build beku.
def main() -> None:
    multiprocessing.freeze_support()
    if sys.platform == "win32" and not disablePowerThrottling():
        print("could not leave Windows power throttling; CPU work may run slower", file=sys.stderr)
    runServer()
