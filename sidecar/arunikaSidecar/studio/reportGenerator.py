# Generator Report Studio: Markdown bersitasi dari source guide dan passage.
import re

from arunikaSidecar.runtimeAdapter import runtimeAdapter, runtimeError
from arunikaSidecar.sourceGuide import languageName

# Pola penanda sitasi [n].
citationPattern = re.compile(r"\[(\d+(?:\s*,\s*\d+)*)\]")
# Pola baris judul `# Judul`.
titleLine = re.compile(r"^\s*#\s+(.+?)\s*#*\s*$")

# Nama bagian template per bahasa output.
sectionNames = {
    "en": {
        "summary": "Executive summary",
        "themes": "Key themes",
        "questions": "Open questions",
        "concepts": "Key concepts",
        "review": "Short-answer questions",
        "glossary": "Glossary",
    },
    "id": {
        "summary": "Ringkasan eksekutif",
        "themes": "Tema utama",
        "questions": "Pertanyaan terbuka",
        "concepts": "Konsep kunci",
        "review": "Pertanyaan isian singkat",
        "glossary": "Glosarium",
    },
}


# Instruksi bagian untuk template Briefing doc atau Study guide.
def templateInstructions(subtype: str, outputLanguage: str) -> str:
    names = sectionNames.get(outputLanguage, sectionNames["en"])
    if subtype == "studyGuide":
        return (
            "Write a study guide for a student preparing for an exam. Use exactly these sections "
            f"as level-2 headings: {names['concepts']} (bullet points of the form "
            f"'Term: explanation'), {names['review']} (5 numbered questions, each followed by its "
            f"answer on the next line), and {names['glossary']} (bullet points of the form "
            "'Term: definition')."
        )
    return (
        "Write a briefing document for a busy reader. Use exactly these sections as level-2 "
        f"headings: {names['summary']} (one paragraph), {names['themes']} (3 to 6 bullet "
        f"points, one sentence each), and {names['questions']} (what the sources leave "
        "unresolved or disagree on)."
    )


# Menyusun system prompt laporan dari template, fokus, dan bahasa.
def systemPrompt(subtype: str, options: dict, outputLanguage: str) -> str:
    if subtype == "custom":
        request = (options.get("customPrompt") or "").strip()
        task = f"Write the report the user asks for: {request} Organize it with level-2 headings."
    else:
        task = templateInstructions(subtype, outputLanguage)
    focus = (options.get("focus") or "").strip()
    focusLine = f"Concentrate on this topic: {focus}\n" if focus else ""
    return (
        f"{task}\n{focusLine}"
        "Start with one line of the form '# Title' that names the report. Write in Markdown: "
        "level-2 headings, short paragraphs, and bullet points; no tables and no code blocks. "
        "Use only the numbered passages and source guides provided. After every sentence that "
        "states a fact, add the number of the passage that supports it in square brackets, for "
        "example: Quantized weights need about four bits per parameter [2]. Never use knowledge "
        "outside the material. Write between 300 and 700 words.\n"
        f"Write in {languageName(outputLanguage)}."
    )


# Menyusun pesan pengguna dari source guide dan passage bernomor.
def userPrompt(guides: list[dict], passages: list[dict]) -> str:
    guideText = "\n\n".join(
        f"{guide['sourceTitle']}\n{guide['summary']}\nTopics: {', '.join(guide['topics'])}"
        for guide in guides
    )
    passageText = "\n\n".join(
        f"[{passage['n']}] ({passage['sourceTitle']})\n{passage['text']}" for passage in passages
    )
    parts = []
    if guideText:
        parts.append(f"Source guides:\n\n{guideText}")
    parts.append(f"Passages:\n\n{passageText}")
    return "\n\n".join(parts)


# Mengambil nomor passage yang dikutip, tanpa duplikat.
def citedNumbers(content: str) -> list[int]:
    numbers: list[int] = []
    for match in citationPattern.finditer(content):
        for part in match.group(1).split(","):
            number = int(part)
            if number not in numbers:
                numbers.append(number)
    return numbers


# Memisahkan baris `# Judul` pertama dari isi laporan.
def splitTitle(content: str) -> tuple[str, str]:
    lines = content.strip().splitlines()
    for index, line in enumerate(lines):
        if not line.strip():
            continue
        match = titleLine.match(line)
        if match:
            return citationPattern.sub("", match.group(1)).strip(), "\n".join(
                lines[index + 1 :]
            ).strip()
        break
    return "", content.strip()


# Membuat laporan dan mengembalikan judul, isi Markdown, dan nomor sitasi.
async def generateReport(adapter: runtimeAdapter, params: dict) -> dict:
    subtype = params.get("subtype") or "briefingDoc"
    options = params.get("options") or {}
    if subtype == "custom" and not (options.get("customPrompt") or "").strip():
        raise runtimeError("invalidRequest", "a custom report needs a description")
    messages = [
        {
            "role": "system",
            "content": systemPrompt(subtype, options, params.get("outputLanguage") or "en"),
        },
        {"role": "user", "content": userPrompt(params.get("guides") or [], params["passages"])},
    ]
    content = ""
    async for channel, delta in adapter.chatStream(messages, {"temperature": 0.3}):
        if channel == "content":
            content += delta
    title, body = splitTitle(content)
    if not body:
        raise runtimeError("emptyOutput", "the model returned an empty report")
    return {"title": title, "contentMarkdown": body, "citedNumbers": citedNumbers(body)}
