"""Sidecar untuk tes: method inti ditambah method khusus tes. Tidak ikut dibundel."""
import asyncio
import os
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

from arunikaSidecar.main import runServer  # noqa: E402


def registerTestHandlers(server) -> None:
    async def echo(params, context):
        return {"text": params["text"]}

    async def noisy(params, context):
        # Meniru pustaka pihak ketiga yang menulis ke stdout; harus berakhir di stderr.
        print("stray output from a library")
        return "ok"

    async def sleep(params, context):
        await asyncio.sleep(params["seconds"])
        return "ok"

    async def crash(params, context):
        # Meniru sidecar yang mati mendadak, untuk tes supervisor di Rust.
        os._exit(3)

    async def freeze(params, context):
        # Memblokir event loop sehingga ping tidak terjawab (sidecar macet).
        time.sleep(params["seconds"])
        return "ok"

    async def stream(params, context):
        # Mengirim token bernomor seperti chat.answer, lalu menunggu (untuk tes pembatalan).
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
