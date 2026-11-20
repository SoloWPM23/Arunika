"""Source guide (SRC-11): ringkasan 3 sampai 5 kalimat dan 3 sampai 7 topik.

Dokumen panjang diringkas per kelompok chunk (`guidePart`), lalu ringkasan bagian digabung
(`guideCombine`). Rust menjalankan setiap panggilan sebagai satu langkah job, sehingga job bisa
dilanjutkan dari kelompok terakhir yang selesai (JOB-04).
"""

from pydantic import BaseModel, Field, ValidationError

from arunikaSidecar.runtimeAdapter import runtimeAdapter, runtimeError

# Satu percobaan awal ditambah 2 percobaan ulang untuk output terstruktur (sama seperti STD-10).
maxStructuredAttempts = 3
languageNames = {"en": "English", "id": "Indonesian"}


class guideResult(BaseModel):
    summary: str = Field(min_length=1)
    topics: list[str] = Field(min_length=1, max_length=7)


partSchema = {
    "type": "object",
    "properties": {
        "summary": {"type": "string"},
        "topics": {"type": "array", "items": {"type": "string"}, "minItems": 1, "maxItems": 7},
    },
    "required": ["summary", "topics"],
    "additionalProperties": False,
}
finalSchema = {
    **partSchema,
    "properties": {
        **partSchema["properties"],
        "topics": {"type": "array", "items": {"type": "string"}, "minItems": 3, "maxItems": 7},
    },
}


def languageName(code: str) -> str:
    return languageNames.get(code.split("-")[0].lower(), code)


def finalInstructions(outputLanguage: str) -> str:
    return (
        f"Write in {languageName(outputLanguage)}. The summary must be 3 to 5 sentences and "
        "describe what the source is about and its main points. List 3 to 7 main topics, "
        "each a short noun phrase. Use only information from the text."
    )


def partMessages(texts: list[str], outputLanguage: str, isWholeSource: bool) -> list[dict]:
    instructions = (
        finalInstructions(outputLanguage)
        if isWholeSource
        else (
            f"Write in {languageName(outputLanguage)}. Summarize this part of a longer source "
            "in 2 to 4 sentences and list up to 7 topics it covers. Use only information from "
            "the text."
        )
    )
    return [
        {"role": "system", "content": "You write concise guides to documents. " + instructions},
        {"role": "user", "content": "\n\n".join(texts)},
    ]


def combineMessages(parts: list[dict], outputLanguage: str) -> list[dict]:
    listing = "\n\n".join(
        f"Part {index}: {part['summary']}\nTopics: {', '.join(part['topics'])}"
        for index, part in enumerate(parts, start=1)
    )
    return [
        {
            "role": "system",
            "content": "You combine part summaries of one document into a single guide. "
            + finalInstructions(outputLanguage),
        },
        {"role": "user", "content": listing},
    ]


async def structuredGuide(
    adapter: runtimeAdapter, messages: list[dict], schema: dict, minTopics: int
) -> dict:
    lastError = "no attempt"
    for _attempt in range(maxStructuredAttempts):
        try:
            raw = await adapter.chatJson(
                messages, schema, "sourceGuide", {"temperature": 0.2, "max_tokens": 800}
            )
            result = guideResult.model_validate(raw)
        except ValidationError as error:
            lastError = str(error)
            continue
        except Exception as error:
            if getattr(error, "kind", None) != "invalidStructuredOutput":
                raise
            lastError = str(error)
            continue
        topics = [topic.strip() for topic in result.topics if topic.strip()]
        if len(topics) < minTopics:
            lastError = f"expected at least {minTopics} topics"
            continue
        return {"summary": result.summary.strip(), "topics": topics}
    raise runtimeError(
        "invalidStructuredOutput", f"the source guide could not be created: {lastError}"
    )


async def guidePart(
    adapter: runtimeAdapter, texts: list[str], outputLanguage: str, isWholeSource: bool
) -> dict:
    schema = finalSchema if isWholeSource else partSchema
    return await structuredGuide(
        adapter,
        partMessages(texts, outputLanguage, isWholeSource),
        schema,
        3 if isWholeSource else 1,
    )


async def guideCombine(adapter: runtimeAdapter, parts: list[dict], outputLanguage: str) -> dict:
    return await structuredGuide(adapter, combineMessages(parts, outputLanguage), finalSchema, 3)
