# Sidecar untuk tes: method inti ditambah method khusus tes.
import asyncio
import os
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from arunikaSidecar.main import runServer  # noqa: E402


# Mendaftarkan method khusus tes.
def registerTestHandlers(server) -> None:
    # Mengembalikan teks yang dikirim.
    async def echo(params, context):
        return {"text": params["text"]}

    # Mencetak ke stdout untuk menguji pengalihan stdout.
    async def noisy(params, context):
        print("stray output from a library")
        return "ok"

    # Menunggu beberapa detik secara async.
    async def sleep(params, context):
        await asyncio.sleep(params["seconds"])
        return "ok"

    # Menghentikan proses secara paksa.
    async def crash(params, context):
        os._exit(3)

    # Memblokir event loop beberapa detik.
    async def freeze(params, context):
        time.sleep(params["seconds"])
        return "ok"

    # Mengirim sejumlah notifikasi token lalu menunggu.
    async def stream(params, context):
        for index in range(params["count"]):
            await context.notify(
                "token", {"requestId": context.requestId, "channel": "content", "delta": str(index)}
            )
        await asyncio.sleep(params.get("holdSeconds", 0))
        return "done"

    server.register("test.echo", echo)
    server.register("test.noisy", noisy)
    server.register("test.sleep", sleep)
    server.register("test.crash", crash)
    server.register("test.freeze", freeze)
    server.register("test.stream", stream)


if __name__ == "__main__":
    runServer(registerTestHandlers)
