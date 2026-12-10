# Tes generator Report Studio.
import asyncio

import pytest

from arunikaSidecar.studio.reportGenerator import generateReport, splitTitle, systemPrompt


# Adapter palsu yang mengirim token dan menyimpan pesan terakhir.
class fakeAdapter:
    # Menyimpan token yang disiapkan.
    def __init__(self, tokens):
        self.tokens = tokens
        self.messages = None

    # Mengirim token dan mencatat pesan.
    async def chatStream(self, messages, options=None):
        self.messages = messages
        for token in self.tokens:
            yield token


# Parameter studio.generate contoh.
params = {
    "type": "report",
    "subtype": "briefingDoc",
    "options": {"focus": "quantization"},
    "guides": [{"sourceTitle": "Quantization.pdf", "summary": "About GGUF.", "topics": ["Q4_K_M"]}],
    "passages": [{"n": 1, "text": "Q4_K_M needs about 8 GB.", "sourceTitle": "Quantization.pdf"}],
    "outputLanguage": "id",
}


# Template menamai bagiannya dalam bahasa output.
def testTemplatesNameTheirSectionsInTheOutputLanguage():
    briefing = systemPrompt("briefingDoc", {"focus": "memory"}, "id")
    assert "Ringkasan eksekutif" in briefing and "Pertanyaan terbuka" in briefing
    assert "Concentrate on this topic: memory" in briefing and "Write in Indonesian" in briefing
    assert "Glossary" in systemPrompt("studyGuide", {}, "en")
    custom = systemPrompt("custom", {"customPrompt": "Compare the two runtimes."}, "en")
    assert "Write the report the user asks for: Compare the two runtimes." in custom


# Laporan memisahkan judul dan mengumpulkan sitasi.
def testReportSeparatesTheTitleAndCollectsCitations():
    adapter = fakeAdapter(
        [
            ("reasoning", "Plan the sections."),
            ("content", "# Memory budgets [1]\n\n## Ringkasan eksekutif\n"),
            ("content", "Q4_K_M needs about 8 GB [1]. Context grows [2, 1]."),
        ]
    )
    result = asyncio.run(generateReport(adapter, params))
    assert result == {
        "title": "Memory budgets",
        "contentMarkdown": (
            "## Ringkasan eksekutif\nQ4_K_M needs about 8 GB [1]. Context grows [2, 1]."
        ),
        "citedNumbers": [1, 2],
    }
    assert "[1] (Quantization.pdf)" in adapter.messages[1]["content"]
    assert "Topics: Q4_K_M" in adapter.messages[1]["content"]


# Laporan tanpa baris judul menyimpan seluruh teks.
def testReportWithoutTitleLineKeepsTheWholeText():
    assert splitTitle("Plain text [1].") == ("", "Plain text [1].")
    assert splitTitle("\n# Title\nBody") == ("Title", "Body")


# Laporan kustom butuh deskripsi dan output kosong gagal.
def testCustomReportNeedsADescriptionAndEmptyOutputFails():
    with pytest.raises(Exception) as missing:
        asyncio.run(generateReport(fakeAdapter([]), {**params, "subtype": "custom", "options": {}}))
    assert getattr(missing.value, "kind", None) == "invalidRequest"
    with pytest.raises(Exception) as empty:
        asyncio.run(generateReport(fakeAdapter([("content", "# Only a title")]), params))
    assert getattr(empty.value, "kind", None) == "emptyOutput"
