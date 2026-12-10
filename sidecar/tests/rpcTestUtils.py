# Utilitas bersama untuk tes JSON-RPC.
import asyncio
import json

from arunikaSidecar.rpcServer import readMessage


# Memecah aliran byte berframing Content-Length menjadi daftar pesan.
def collectMessages(data: bytes) -> list[dict]:
    # Membaca semua pesan dari byte yang sudah dimasukkan ke reader.
    async def decode() -> list[dict]:
        reader = asyncio.StreamReader()
        reader.feed_data(data)
        reader.feed_eof()
        messages = []
        while (body := await readMessage(reader)) is not None:
            messages.append(json.loads(body))
        return messages

    return asyncio.run(decode())


# Mengelompokkan pesan berdasarkan id.
def byId(messages: list[dict]) -> dict:
    return {message.get("id"): message for message in messages}
