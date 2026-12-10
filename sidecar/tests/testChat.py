# Tes method chat: prompt, streaming, NOT_FOUND, dan saran pertanyaan.
import asyncio

import pytest

from arunikaSidecar.chat import (
    answer,
    answerMessages,
    citedNumbers,
    notFoundGate,
    suggest,
    systemPrompt,
)
from arunikaSidecar.runtimeAdapter import runtimeError


# Adapter palsu dengan token dan jawaban JSON yang disiapkan.
class fakeAdapter:
    # Menyimpan token, jawaban, dan pesan yang diterima.
    def __init__(self, tokens=None, answers=None):
        self.tokens = tokens or []
        self.answers = list(answers or [])
        self.messages = None

    # Mengirim token yang disiapkan.
    async def chatStream(self, messages, options=None):
        self.messages = messages
        for token in self.tokens:
            yield token

    # Mengembalikan jawaban JSON berikutnya.
    async def chatJson(self, messages, jsonSchema, schemaName, options=None):
        self.messages = messages
        result = self.answers.pop(0)
        if isinstance(result, Exception):
            raise result
        return result


# Passage contoh untuk tes.
passages = [{"n": 1, "text": "Q4_K_M needs about 8 GB.", "sourceTitle": "Quantization.pdf"}]


# Menjalankan chat.answer dan mengumpulkan token yang dikirim.
def run(adapter, params):
    sent = []

    # Mencatat token yang dikirim.
    async def sendToken(channel, delta):
        sent.append((channel, delta))

    return asyncio.run(answer(adapter, params, sendToken)), sent


# System prompt mengikuti aturan sitasi dan konfigurasi chat.
def testPromptFollowsCht05AndChatConfig():
    prompt = systemPrompt(
        {"style": "learningGuide", "responseLength": "shorter", "outputLanguage": "id"}
    )
    assert "exactly NOT_FOUND" in prompt and "[2]" in prompt
    assert "Answer only the last question" in prompt
    assert "tutor" in prompt and "1 to 3 sentences" in prompt and "Write in Indonesian" in prompt
    assert prompt.index("tutor") < prompt.index("numbered passages")
    custom = systemPrompt({"style": "custom", "customPrompt": "Act as a thesis supervisor"})
    assert "never drop it: Act as a thesis supervisor" in custom
    assert "3 to 5 sentences" in systemPrompt({})
    assert "at least 3 paragraphs" in systemPrompt({"responseLength": "longer"})


# Passage diberi nomor dan sitasi lama dihapus dari riwayat.
def testMessagesNumberPassagesAndStripOldCitations():
    history = [
        {"role": "user", "content": "First?"},
        {"role": "assistant", "content": "It is 8 GB [1][2]."},
    ]
    messages = answerMessages("Why?", history, passages, {})
    assert messages[2] == {"role": "assistant", "content": "It is 8 GB ."}
    assert (
        messages[-1]["content"]
        == "Passages:\n\n[1] (Quantization.pdf)\nQ4_K_M needs about 8 GB.\n\nQuestion: Why?"
    )


# Reasoning dan konten di-stream, lalu sitasi dikumpulkan.
def testStreamsReasoningAndContentThenCollectsCitations():
    adapter = fakeAdapter(
        tokens=[
            ("reasoning", "Think."),
            ("content", "About 8 GB [1]."),
            ("content", " Faster [1, 2]."),
        ]
    )
    result, sent = run(adapter, {"question": "How much?", "passages": passages})
    assert sent == [
        ("reasoning", "Think."),
        ("content", "About 8 GB [1]."),
        ("content", " Faster [1, 2]."),
    ]
    assert result == {
        "content": "About 8 GB [1]. Faster [1, 2].",
        "notFound": False,
        "citedNumbers": [1, 2],
    }


# NOT_FOUND tidak pernah dikirim ke UI.
def testNotFoundIsNeverStreamedToTheUi():
    adapter = fakeAdapter(tokens=[("content", "NOT_"), ("content", "FOUND"), ("content", "\n")])
    result, sent = run(adapter, {"question": "Unrelated?", "passages": passages})
    assert sent == []
    assert result == {"content": "", "notFound": True, "citedNumbers": []}


# NOT_FOUND setelah teks lain tetap berarti not found.
def testNotFoundAfterOtherTextStillMeansNotFound():
    adapter = fakeAdapter(tokens=[("content", "Something unrelated [1].\n\nNOT_FOUND")])
    result, _ = run(adapter, {"question": "Unrelated?", "passages": passages})
    assert result == {"content": "", "notFound": True, "citedNumbers": []}
    adapter = fakeAdapter(tokens=[("content", "The flag NOT_FOUND_X is set [1].")])
    result, _ = run(adapter, {"question": "Flag?", "passages": passages})
    assert result["notFound"] is False


# Gate melepas token yang ditahan setelah jawaban menyimpang dari NOT_FOUND.
def testGateReleasesHeldTokensOnceTheAnswerDiverges():
    gate = notFoundGate()
    assert gate.push("NO") == ""
    assert gate.push("T sure [1]") == "NOT sure [1]"
    assert gate.push(" more") == " more"
    assert citedNumbers("a [3] b [1][3] c [2, 4]") == [3, 1, 2, 4]


# Saran pertanyaan mencoba ulang output yang tidak valid.
def testSuggestRetriesInvalidOutput():
    good = {"questions": ["What is Q5?", "How fast is it?", "Which GPU?"]}
    adapter = fakeAdapter(
        answers=[{"questions": ["only one"]}, runtimeError("invalidStructuredOutput", "bad"), good]
    )
    assert asyncio.run(suggest(adapter, "Q?", "A [1].", "en")) == good
    assert "[1]" not in adapter.messages[1]["content"]


# Saran pertanyaan berhenti setelah tiga percobaan.
def testSuggestGivesUpAfterThreeAttempts():
    adapter = fakeAdapter(answers=[{"questions": []}] * 3)
    with pytest.raises(Exception) as error:
        asyncio.run(suggest(adapter, "Q?", "A.", "en"))
    assert getattr(error.value, "kind", None) == "invalidStructuredOutput"
