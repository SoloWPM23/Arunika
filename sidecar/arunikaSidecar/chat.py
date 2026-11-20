"""Chat dengan sitasi (CHT-05, CHT-06, CHT-11): `chat.answer` dan `chat.suggest`
(Architecture.md 5.2).

Jawaban di-stream lewat notifikasi `token` dengan channel `reasoning` atau `content`. Token jawaban
ditahan selama teksnya masih bisa menjadi awal dari `NOT_FOUND`, agar UI tidak menampilkan
penanda itu.
"""

import re

from pydantic import BaseModel, Field, ValidationError

from arunikaSidecar.rpcServer import rpcServer
from arunikaSidecar.runtimeAdapter import runtimeAdapter, runtimeError
from arunikaSidecar.runtimeConfig import runtimeState
from arunikaSidecar.sourceGuide import languageName, maxStructuredAttempts

notFoundMarker = "NOT_FOUND"
citationPattern = re.compile(r"\[(\d+(?:\s*,\s*\d+)*)\]")
notFoundLine = re.compile(r"^\s*NOT_FOUND\s*\.?\s*$", re.MULTILINE)

# Peran dan panjang diletakkan sebelum aturan sitasi. Pada uji 2026-11-21 dengan Gemma 4 E2B,
# urutan ini dan target panjang dengan angka membuat Learning guide diakhiri pertanyaan penuntun
# pada 5 dari 6 jawaban (sebelumnya 1 dari 6), dan Shorter, Default, Longer berbeda nyata.
styleInstructions = {
    "default": "You give balanced answers for research and brainstorming.",
    "learningGuide": (
        "You are a patient tutor. Explain step by step in plain words and say why each point "
        "matters. Always end with one short question that checks the reader's understanding; "
        "that final question does not need a passage number."
    ),
}
lengthInstructions = {
    "shorter": "Answer in 1 to 3 sentences.",
    "default": "Answer in 3 to 5 sentences.",
    "longer": (
        "Answer in at least 3 paragraphs of 3 to 5 sentences, covering everything the passages "
        "say about the question."
    ),
}


def customRole(custom: str) -> str:
    return (
        f"You play this role in every answer and never drop it: {custom} "
        "Let the role decide your tone and what you point out. Remarks made in the role, such as "
        "a critique or a request for evidence, end with the number of the passage they are about."
    )


def systemPrompt(chatConfig: dict) -> str:
    style = chatConfig.get("style") or "default"
    custom = (chatConfig.get("customPrompt") or "").strip()
    role = (
        customRole(custom)
        if style == "custom" and custom
        else styleInstructions.get(style, styleInstructions["default"])
    )
    length = lengthInstructions.get(
        chatConfig.get("responseLength") or "default", lengthInstructions["default"]
    )
    language = languageName(chatConfig.get("outputLanguage") or "en")
    return (
        f"{role}\n{length}\n"
        "Use only the numbered passages provided. After every sentence that states a fact, add the "
        "number of the passage that supports it in square brackets, for example: Quantized weights "
        "need about four bits per parameter [2]. A sentence supported by two passages ends like "
        "this [1][3]. If the passages do not contain the answer, reply with exactly "
        f"{notFoundMarker} and nothing else. "
        "Never use knowledge outside the passages. Do not use Markdown formatting. "
        "Answer only the last question; earlier messages are context only.\n"
        f"Write in {language}."
    )


def stripCitations(text: str) -> str:
    return citationPattern.sub("", text).replace("  ", " ").strip()


def answerMessages(
    question: str, history: list[dict], passages: list[dict], chatConfig: dict
) -> list[dict]:
    messages = [{"role": "system", "content": systemPrompt(chatConfig)}]
    # Penanda [n] di riwayat menunjuk passage lama, jadi dibuang agar tidak tertukar
    # dengan passage baru.
    for turn in history:
        content = turn["content"] if turn["role"] == "user" else stripCitations(turn["content"])
        messages.append({"role": turn["role"], "content": content})
    blocks = "\n\n".join(
        f"[{passage['n']}] ({passage['sourceTitle']})\n{passage['text']}" for passage in passages
    )
    messages.append({"role": "user", "content": f"Passages:\n\n{blocks}\n\nQuestion: {question}"})
    return messages


def citedNumbers(content: str) -> list[int]:
    numbers: list[int] = []
    for match in citationPattern.finditer(content):
        for part in match.group(1).split(","):
            number = int(part)
            if number not in numbers:
                numbers.append(number)
    return numbers


class notFoundGate:
    """Menahan token jawaban selama teks yang terkumpul masih bisa menjadi awal dari NOT_FOUND."""

    def __init__(self):
        self.held = ""
        self.released = False

    def push(self, delta: str) -> str:
        if self.released:
            return delta
        self.held += delta
        candidate = self.held.strip()
        if (
            candidate
            and not notFoundMarker.startswith(candidate)
            and not candidate.startswith(notFoundMarker)
        ):
            self.released = True
            return self.held
        return ""


async def answer(adapter: runtimeAdapter, params: dict, sendToken) -> dict:
    messages = answerMessages(
        params["question"],
        params.get("history") or [],
        params["passages"],
        params.get("chatConfig") or {},
    )
    gate = notFoundGate()
    content = ""
    async for channel, delta in adapter.chatStream(messages):
        if channel == "reasoning":
            await sendToken("reasoning", delta)
            continue
        content += delta
        visible = gate.push(delta)
        if visible:
            await sendToken("content", visible)
    # Model kecil kadang menulis NOT_FOUND setelah teks lain; penanda di baris mana pun berarti
    # jawabannya tidak ada di passage.
    if not content.strip() or notFoundLine.search(content):
        return {"content": "", "notFound": True, "citedNumbers": []}
    return {"content": content.strip(), "notFound": False, "citedNumbers": citedNumbers(content)}


class suggestResult(BaseModel):
    questions: list[str] = Field(min_length=3, max_length=3)


suggestSchema = {
    "type": "object",
    "properties": {
        "questions": {"type": "array", "items": {"type": "string"}, "minItems": 3, "maxItems": 3}
    },
    "required": ["questions"],
    "additionalProperties": False,
}


async def suggest(
    adapter: runtimeAdapter, question: str, answerText: str, outputLanguage: str
) -> dict:
    messages = [
        {
            "role": "system",
            "content": (
                f"Write in {languageName(outputLanguage)}. "
                "Suggest exactly 3 short follow-up questions "
                "the reader could ask next about the same sources. Each question is one sentence, "
                "different from the original question, and answerable from the same material."
            ),
        },
        {
            "role": "user",
            "content": f"Question: {question}\n\nAnswer: {stripCitations(answerText)}",
        },
    ]
    lastError = None
    for _ in range(maxStructuredAttempts):
        try:
            parsed = suggestResult.model_validate(
                await adapter.chatJson(messages, suggestSchema, "followUpQuestions")
            )
            return {"questions": [text.strip() for text in parsed.questions]}
        except ValidationError as error:
            lastError = runtimeError("invalidStructuredOutput", str(error))
        except Exception as error:
            if getattr(error, "kind", None) != "invalidStructuredOutput":
                raise
            lastError = error
    raise lastError


def registerChatHandlers(server: rpcServer, state: runtimeState) -> None:
    async def chatAnswer(params: dict, context) -> dict:
        from arunikaSidecar.ingestHandlers import requireParams

        requireParams(params, "question", "passages")

        async def sendToken(channel: str, delta: str) -> None:
            await context.notify(
                "token", {"requestId": context.requestId, "channel": channel, "delta": delta}
            )

        return await answer(state.requireAdapter(), params, sendToken)

    async def chatSuggest(params: dict, context) -> dict:
        from arunikaSidecar.ingestHandlers import requireParams

        requireParams(params, "question", "answer")
        return await suggest(
            state.requireAdapter(),
            params["question"],
            params["answer"],
            params.get("outputLanguage") or "en",
        )

    server.register("chat.answer", chatAnswer)
    server.register("chat.suggest", chatSuggest)
