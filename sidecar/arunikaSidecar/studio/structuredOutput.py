# Permintaan JSON terstruktur generator Studio dengan validasi dan percobaan ulang.
from typing import Any, Callable

from pydantic import ValidationError

from arunikaSidecar.runtimeAdapter import runtimeAdapter, runtimeError
from arunikaSidecar.sourceGuide import maxStructuredAttempts


# Teks yang wajib berisi setelah spasi dibuang.
def requireText(value: str) -> str:
    if not value.strip():
        raise ValueError("text must not be empty")
    return value.strip()


# Meminta JSON sampai lolos parse, lalu mengembalikan hasil parse dan nomor percobaan yang berhasil.
async def generateStructured(
    adapter: runtimeAdapter,
    messages: list[dict],
    schema: dict,
    schemaName: str,
    parse: Callable[[dict], Any],
) -> tuple[Any, int]:
    lastError = None
    for attempt in range(1, maxStructuredAttempts + 1):
        try:
            raw = await adapter.chatJson(messages, schema, schemaName, {"temperature": 0.3})
            return parse(raw), attempt
        except (ValidationError, ValueError) as error:
            lastError = runtimeError("invalidStructuredOutput", str(error))
        except Exception as error:
            if getattr(error, "kind", None) != "invalidStructuredOutput":
                raise
            lastError = error
    raise lastError
