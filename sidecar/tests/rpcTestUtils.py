"""Utilitas bersama untuk tes JSON-RPC."""
import asyncio
import json

from arunikaSidecar.rpcServer import readMessage


def collectMessages(data: bytes) -> list[dict]:
    """Memecah aliran byte berframing Content-Length menjadi daftar pesan."""

    async def decode() -> list[dict]:
        reader = asyncio.StreamReader()
        reader.feed_data(data)
        reader.feed_eof()
        messages = []
        while (body := await readMessage(reader)) is not None:
            messages.append(json.loads(body))
        return messages

    return asyncio.run(decode())


def byId(messages: list[dict]) -> dict:
    return {message.get("id"): message for message in messages}
