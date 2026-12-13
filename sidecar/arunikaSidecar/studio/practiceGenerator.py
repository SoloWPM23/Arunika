# Generator Flashcards dan Quiz Studio: JSON terstruktur bersitasi dari source guide dan passage.
import random

from pydantic import BaseModel, Field, ValidationError, field_validator

from arunikaSidecar.runtimeAdapter import runtimeAdapter, runtimeError
from arunikaSidecar.sourceGuide import languageName, maxStructuredAttempts
from arunikaSidecar.studio.reportGenerator import userPrompt

# Jumlah item per tingkat jumlah untuk setiap tipe.
itemCounts = {
    "flashcards": {"fewer": 10, "standard": 20, "more": 30},
    "quiz": {"fewer": 5, "standard": 10, "more": 15},
}
# Arti setiap tingkat kesulitan untuk model.
difficultyGuides = {
    "easy": "Ask about facts, names, numbers, and definitions stated directly in the material.",
    "medium": "Ask about understanding: why something happens and how concepts relate.",
    "hard": "Ask about applying, comparing, and reasoning across passages.",
}


# Teks yang wajib berisi setelah spasi dibuang.
def requireText(value: str) -> str:
    if not value.strip():
        raise ValueError("text must not be empty")
    return value.strip()


# Satu kartu tanya jawab.
class flashcard(BaseModel):
    question: str
    answer: str
    citations: list[int]

    _text = field_validator("question", "answer")(requireText)


# Satu soal pilihan ganda empat opsi.
class quizQuestion(BaseModel):
    prompt: str
    options: list[str] = Field(min_length=4, max_length=4)
    correctIndex: int = Field(ge=0, le=3)
    explanation: str
    citations: list[int]

    _text = field_validator("prompt", "explanation")(requireText)

    # Memastikan keempat opsi berisi dan berbeda.
    @field_validator("options")
    @classmethod
    def distinctOptions(cls, options: list[str]) -> list[str]:
        cleaned = [requireText(option) for option in options]
        if len({option.lower() for option in cleaned}) != 4:
            raise ValueError("options must be four different answers")
        return cleaned


# Membuat skema JSON dengan jumlah item tetap.
def schemaFor(kind: str, count: int) -> dict:
    citations = {"type": "array", "items": {"type": "integer"}}
    if kind == "flashcards":
        item = {
            "type": "object",
            "properties": {
                "question": {"type": "string"},
                "answer": {"type": "string"},
                "citations": citations,
            },
            "required": ["question", "answer", "citations"],
            "additionalProperties": False,
        }
        listName = "cards"
    else:
        item = {
            "type": "object",
            "properties": {
                "prompt": {"type": "string"},
                "options": {
                    "type": "array",
                    "items": {"type": "string"},
                    "minItems": 4,
                    "maxItems": 4,
                },
                "correctIndex": {"type": "integer", "minimum": 0, "maximum": 3},
                "explanation": {"type": "string"},
                "citations": citations,
            },
            "required": ["prompt", "options", "correctIndex", "explanation", "citations"],
            "additionalProperties": False,
        }
        listName = "questions"
    return {
        "type": "object",
        "properties": {
            "title": {"type": "string"},
            listName: {"type": "array", "items": item, "minItems": count, "maxItems": count},
        },
        "required": ["title", listName],
        "additionalProperties": False,
    }


# Menyusun instruksi sistem sesuai tipe, jumlah, kesulitan, fokus, dan bahasa.
def systemPrompt(kind: str, count: int, options: dict, outputLanguage: str) -> str:
    if kind == "flashcards":
        task = (
            f"Write exactly {count} study flashcards. Each card has a short question and an answer "
            "of one or two sentences."
        )
    else:
        task = (
            f"Write exactly {count} multiple-choice questions. Each has 4 options with exactly one "
            "correct answer, plausible wrong options, and a one or two sentence explanation of why "
            "the correct option is right. correctIndex is the 0-based position of the correct "
            "option."
        )
    focus = (options.get("focus") or "").strip()
    focusLine = f"Concentrate on this topic: {focus}\n" if focus else ""
    difficulty = difficultyGuides.get(
        options.get("difficulty") or "medium", difficultyGuides["medium"]
    )
    return (
        f"{task}\n{difficulty}\n{focusLine}"
        "Cover different parts of the material and never repeat a question. Use only the numbered "
        "passages and source guides provided, never outside knowledge. Put the numbers of the "
        "passages that support each item in its citations list, and do not write passage numbers "
        "inside the text. Give the set a short title.\n"
        f"Write in {languageName(outputLanguage)}."
    )


# Mengacak urutan opsi setiap soal dan menyesuaikan posisi jawaban benar.
def shuffleOptions(questions: list[quizQuestion], rng: random.Random) -> list[dict]:
    shuffled = []
    for question in questions:
        order = list(range(4))
        rng.shuffle(order)
        item = question.model_dump()
        item["options"] = [question.options[index] for index in order]
        item["correctIndex"] = order.index(question.correctIndex)
        shuffled.append(item)
    return shuffled


# Membuat Flashcards atau Quiz dan mengembalikan judul dan isi JSON.
async def generatePractice(
    adapter: runtimeAdapter, params: dict, rng: random.Random | None = None
) -> dict:
    kind = params["type"]
    options = params.get("options") or {}
    count = itemCounts[kind].get(options.get("count") or "standard", itemCounts[kind]["standard"])
    messages = [
        {
            "role": "system",
            "content": systemPrompt(kind, count, options, params.get("outputLanguage") or "en"),
        },
        {"role": "user", "content": userPrompt(params.get("guides") or [], params["passages"])},
    ]
    listName, itemModel = (
        ("cards", flashcard) if kind == "flashcards" else ("questions", quizQuestion)
    )
    lastError = None
    for _ in range(maxStructuredAttempts):
        try:
            raw = await adapter.chatJson(
                messages, schemaFor(kind, count), kind, {"temperature": 0.3}
            )
            items = [itemModel.model_validate(item) for item in raw.get(listName) or []]
            if len(items) != count:
                raise ValueError(f"expected {count} items, got {len(items)}")
            break
        except (ValidationError, ValueError) as error:
            lastError = runtimeError("invalidStructuredOutput", str(error))
        except Exception as error:
            if getattr(error, "kind", None) != "invalidStructuredOutput":
                raise
            lastError = error
    else:
        raise lastError
    content = (
        [item.model_dump() for item in items]
        if kind == "flashcards"
        else shuffleOptions(items, rng or random.Random())
    )
    return {"title": str(raw.get("title") or "").strip(), "contentJson": {listName: content}}
