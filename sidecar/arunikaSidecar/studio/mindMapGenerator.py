# Generator Mind Map Studio: pohon topik tiga level dari source guide dan passage.
from pydantic import BaseModel, Field, field_validator

from arunikaSidecar.runtimeAdapter import runtimeAdapter
from arunikaSidecar.sourceGuide import languageName
from arunikaSidecar.studio.reportGenerator import userPrompt
from arunikaSidecar.studio.structuredOutput import generateStructured, requireText

# Batas jumlah topik utama dan subtopik per topik.
topicRange, subtopicRange = (4, 7), (2, 5)


# Subtopik di level ketiga.
class subtopic(BaseModel):
    label: str

    _label = field_validator("label")(requireText)


# Topik utama beserta subtopiknya.
class topic(BaseModel):
    label: str
    children: list[subtopic] = Field(min_length=subtopicRange[0], max_length=subtopicRange[1])

    _label = field_validator("label")(requireText)


# Akar pohon beserta topik utamanya.
class mindMapRoot(BaseModel):
    label: str
    children: list[topic] = Field(min_length=topicRange[0], max_length=topicRange[1])

    _label = field_validator("label")(requireText)


# Skema node dengan anak opsional sesuai level.
def nodeSchema(children: dict | None) -> dict:
    properties = {"label": {"type": "string"}}
    if children:
        properties["children"] = children
    return {
        "type": "object",
        "properties": properties,
        "required": list(properties),
        "additionalProperties": False,
    }


# Skema JSON Mind Map dengan jumlah topik dan subtopik dibatasi.
def mindMapSchema() -> dict:
    subtopics = {
        "type": "array",
        "items": nodeSchema(None),
        "minItems": subtopicRange[0],
        "maxItems": subtopicRange[1],
    }
    topics = {
        "type": "array",
        "items": nodeSchema(subtopics),
        "minItems": topicRange[0],
        "maxItems": topicRange[1],
    }
    return {
        "type": "object",
        "properties": {"title": {"type": "string"}, "root": nodeSchema(topics)},
        "required": ["title", "root"],
        "additionalProperties": False,
    }


# Menyusun instruksi sistem Mind Map sesuai fokus dan bahasa.
def systemPrompt(options: dict, outputLanguage: str) -> str:
    focus = (options.get("focus") or "").strip()
    focusLine = f"Concentrate on this topic: {focus}\n" if focus else ""
    return (
        "Build a mind map of the material. The root is the overall theme. Give it "
        f"{topicRange[0]} to {topicRange[1]} main topics, and give each main topic "
        f"{subtopicRange[0]} to {subtopicRange[1]} subtopics. Every label is a short phrase of 2 "
        "to 6 words, not a sentence. Cover different parts of the material without repeating a "
        "label. Use only the source guides and passages provided, and do not write passage "
        "numbers. Give the mind map a short title.\n"
        f"{focusLine}Write in {languageName(outputLanguage)}."
    )


# Mengubah akar tervalidasi menjadi pohon dengan daftar anak di setiap node.
def treeOf(root: mindMapRoot) -> dict:
    return {
        "label": root.label,
        "children": [
            {
                "label": item.label,
                "children": [{"label": leaf.label, "children": []} for leaf in item.children],
            }
            for item in root.children
        ],
    }


# Membuat Mind Map dan mengembalikan judul, pohon, dan nomor percobaan yang berhasil.
async def generateMindMap(adapter: runtimeAdapter, params: dict) -> dict:
    messages = [
        {
            "role": "system",
            "content": systemPrompt(
                params.get("options") or {}, params.get("outputLanguage") or "en"
            ),
        },
        {"role": "user", "content": userPrompt(params.get("guides") or [], params["passages"])},
    ]

    # Memvalidasi pohon lalu mengembalikan judul dan akar.
    def parse(raw: dict) -> tuple[str, mindMapRoot]:
        return str(raw.get("title") or "").strip(), mindMapRoot.model_validate(raw.get("root"))

    (title, root), attempts = await generateStructured(
        adapter, messages, mindMapSchema(), "mindMap", parse
    )
    return {"title": title, "contentJson": {"root": treeOf(root)}, "attempts": attempts}
