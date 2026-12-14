# Tes generator Mind Map Studio.
import asyncio

import pytest

from arunikaSidecar.rpcServer import rpcError
from arunikaSidecar.studio.mindMapGenerator import generateMindMap, mindMapSchema, systemPrompt
from testPractice import fakeAdapter

# Parameter studio.generate contoh.
params = {
    "type": "mindMap",
    "options": {"focus": "memory"},
    "guides": [],
    "passages": [{"n": 1, "text": "Q4_K_M needs about 8 GB.", "sourceTitle": "Q.pdf"}],
    "outputLanguage": "id",
}


# Membuat jawaban model dengan jumlah topik dan subtopik tertentu.
def answer(topics: int, subtopics: int = 2) -> dict:
    return {
        "title": " Memori model ",
        "root": {
            "label": "Local AI",
            "children": [
                {
                    "label": f"Topic {t}",
                    "children": [{"label": f"Sub {t}.{s}"} for s in range(subtopics)],
                }
                for t in range(topics)
            ],
        },
    }


# Skema membatasi jumlah topik dan subtopik, dan instruksi memuat fokus serta bahasa.
def testSchemaAndPromptFollowTheLimits():
    topics = mindMapSchema()["properties"]["root"]["properties"]["children"]
    subtopics = topics["items"]["properties"]["children"]
    assert (topics["minItems"], topics["maxItems"]) == (4, 7)
    assert (subtopics["minItems"], subtopics["maxItems"]) == (2, 5)
    assert "children" not in subtopics["items"]["properties"]
    prompt = systemPrompt({"focus": "memory"}, "id")
    assert "Concentrate on this topic: memory" in prompt and "Write in Indonesian" in prompt


# Pohon tervalidasi diberi daftar anak di setiap node, dan percobaan yang berhasil dilaporkan.
def testTreeIsNormalizedAndAttemptsAreReported():
    adapter = fakeAdapter([answer(3), answer(4, 3)])
    result = asyncio.run(generateMindMap(adapter, params))
    root = result["contentJson"]["root"]
    assert (result["title"], result["attempts"], len(adapter.calls)) == ("Memori model", 2, 2)
    assert len(root["children"]) == 4 and root["children"][0]["children"][0] == {
        "label": "Sub 0.0",
        "children": [],
    }


# Pohon yang tetap tidak valid gagal dengan invalidStructuredOutput setelah 3 percobaan.
def testInvalidTreeFailsAfterThreeAttempts():
    empty = answer(4)
    empty["root"]["label"] = "  "
    with pytest.raises(rpcError) as raised:
        asyncio.run(generateMindMap(fakeAdapter([empty, answer(8), answer(4, 1)]), params))
    assert raised.value.kind == "invalidStructuredOutput"
