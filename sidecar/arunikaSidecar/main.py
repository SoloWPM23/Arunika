"""Entry point sidecar. Stdout dialihkan sebelum pustaka berat diimpor (Architecture.md 5.1)."""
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
from arunikaSidecar.runtimeConfig import registerRuntimeHandlers, runtimeState

protocolVersion = 1


def redirectStdout() -> int:
    """Menyimpan stdout asli untuk RPC, lalu mengarahkan descriptor 1 ke stderr."""
    sys.stdout.flush()
    rpcFd = os.dup(1)
    os.dup2(2, 1)
    if sys.platform == "win32":
        import msvcrt

        # Mode biner mencegah \n diubah menjadi \r\n di aliran RPC.
        msvcrt.setmode(rpcFd, os.O_BINARY)
    return rpcFd


def makeWriter(fd: int) -> Callable[[bytes], None]:
    def writeAll(data: bytes) -> None:
        view = memoryview(data)
        while view:
            written = os.write(fd, view)
            view = view[written:]

    return writeAll


def registerCoreHandlers(server: rpcServer) -> None:
    async def initialize(params: dict, context) -> dict:
        return {
            "sidecarVersion": __version__,
            "protocolVersion": protocolVersion,
            "capabilities": [],
        }

    async def ping(params: dict, context) -> str:
        return "ok"

    server.register("initialize", initialize)
    server.register("ping", ping)
    # Satu state runtime dipakai bersama oleh config.update dan method yang memanggil model.
    state = runtimeState()
    registerRuntimeHandlers(server, state)
    registerIngestHandlers(server, state)
    registerChatHandlers(server, state)


async def serveStdio(rpcFd: int, registerExtra: Callable[[rpcServer], None] | None) -> None:
    loop = asyncio.get_running_loop()
    reader = asyncio.StreamReader()

    # Stdin dibaca di thread terpisah agar berjalan sama di pipe Windows maupun konsol.
    def pumpStdin() -> None:
        # Dibaca langsung dari descriptor, bukan lewat sys.stdin.buffer: BufferedReader memegang
        # lock selama menunggu data, dan lock itu membuat interpreter crash saat finalisasi
        # setelah shutdown jika stdin masih terbuka.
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


def runServer(registerExtra: Callable[[rpcServer], None] | None = None) -> None:
    rpcFd = redirectStdout()
    asyncio.run(serveStdio(rpcFd, registerExtra))


def main() -> None:
    multiprocessing.freeze_support()
    runServer()
