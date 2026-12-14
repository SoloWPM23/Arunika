# Tes generator Flashcards dan Quiz Studio.
import asyncio
import random

import pytest

from arunikaSidecar.rpcServer import rpcError
from arunikaSidecar.studio.practiceGenerator import generatePractice, schemaFor, systemPrompt


# Adapter palsu yang mengembalikan jawaban JSON berurutan dan mencatat panggilan.
class fakeAdapter:
    # Menyimpan jawaban yang disiapkan.
    def __init__(self, answers):
        self.answers = list(answers)
        self.calls = []

    # Mengembalikan jawaban berikutnya dan mencatat skema yang diminta.
    async def chatJson(self, messages, jsonSchema, schemaName, options=None):
        self.calls.append({"messages": messages, "schema": jsonSchema, "name": schemaName})
        return self.answers.pop(0)


# Parameter studio.generate contoh dengan jumlah sedikit.
def practiceParams(kind: str) -> dict:
    return {
        "type": kind,
        "options": {"count": "fewer", "difficulty": "hard", "focus": "memory"},
        "guides": [],
        "passages": [{"n": 1, "text": "Q4_K_M needs about 8 GB.", "sourceTitle": "Q.pdf"}],
        "outputLanguage": "id",
    }


# Satu soal Quiz dengan jawaban benar di opsi kedua.
def question(prompt: str) -> dict:
    return {
        "prompt": prompt,
        "options": ["4 GB", "8 GB", "16 GB", "32 GB"],
        "correctIndex": 1,
        "explanation": "It needs 8 GB.",
        "citations": [1],
    }


# Instruksi memuat jumlah, kesulitan, fokus, dan bahasa; skema mengunci jumlah item.
def testPromptAndSchemaFollowTheOptions():
    prompt = systemPrompt("quiz", 5, {"difficulty": "hard", "focus": "memory"}, "id")
    assert "exactly 5 multiple-choice" in prompt and "applying, comparing" in prompt
    assert "Concentrate on this topic: memory" in prompt and "Write in Indonesian" in prompt
    cards = schemaFor("flashcards", 10)["properties"]["cards"]
    assert (cards["minItems"], cards["maxItems"]) == (10, 10)


# Opsi Quiz diacak dan correctIndex tetap menunjuk jawaban yang sama.
def testQuizOptionsAreShuffledWithTheAnswer():
    adapter = fakeAdapter([{"title": "Memori", "questions": [question(f"Q{i}") for i in range(5)]}])
    result = asyncio.run(generatePractice(adapter, practiceParams("quiz"), random.Random(3)))
    questions = result["contentJson"]["questions"]
    assert result["title"] == "Memori" and len(questions) == 5
    assert all(item["options"][item["correctIndex"]] == "8 GB" for item in questions)
    assert {item["correctIndex"] for item in questions} != {1}


# Output yang tidak valid dicoba ulang, lalu gagal dengan invalidStructuredOutput setelah 3 kali.
def testInvalidOutputIsRetriedThenFails():
    broken = {"title": "x", "questions": [question("Q")] * 4}
    sameOptions = {
        "title": "x",
        "questions": [{**question("Q"), "options": ["a", "a", "b", "c"]}] * 5,
    }
    good = {"title": "x", "questions": [question(f"Q{i}") for i in range(5)]}
    adapter = fakeAdapter([broken, sameOptions, good])
    result = asyncio.run(generatePractice(adapter, practiceParams("quiz")))
    assert len(result["contentJson"]["questions"]) == 5
    assert len(adapter.calls) == 3 and result["attempts"] == 3
    with pytest.raises(rpcError) as raised:
        asyncio.run(generatePractice(fakeAdapter([broken] * 3), practiceParams("quiz")))
    assert raised.value.kind == "invalidStructuredOutput"


# Flashcards memakai jumlah dari tingkat jumlah dan menolak jawaban kosong.
def testFlashcardsUseTheCountLevelAndRejectEmptyAnswers():
    card = {"question": "Q", "answer": "A", "citations": [1]}
    empty = {"title": "x", "cards": [{**card, "answer": " "}] * 10}
    adapter = fakeAdapter([empty, {"title": "Kartu", "cards": [card] * 10}])
    result = asyncio.run(generatePractice(adapter, practiceParams("flashcards")))
    assert len(result["contentJson"]["cards"]) == 10 and len(adapter.calls) == 2
    assert adapter.calls[0]["schema"]["properties"]["cards"]["minItems"] == 10
