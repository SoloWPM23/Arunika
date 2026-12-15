# Tes method rerank.score: model belum terpasang, hasil skor, dan model asli bila tersedia.
import asyncio

import pytest

from arunikaSidecar.reranker import encoderLoader, registerRerankHandlers, rerankerDir
from arunikaSidecar.rpcServer import rpcError, rpcServer


# Cross-encoder palsu yang memberi skor sesuai panjang passage.
class fakeEncoder:
    # Mengembalikan panjang setiap passage sebagai skor.
    def score(self, question: str, passages: list[str]) -> list[float]:
        return [float(len(passage)) for passage in passages]


# Pemuat palsu yang selalu mengembalikan encoder palsu.
class fakeLoader:
    # Mengembalikan encoder palsu.
    def get(self) -> fakeEncoder:
        return fakeEncoder()


# Menjalankan rerank.score dengan pemuat tertentu.
def runScore(loader, params: dict):
    # Memanggil handler secara langsung.
    async def run():
        server = rpcServer(lambda data: None)
        registerRerankHandlers(server, loader)
        return await server.handlers["rerank.score"](params, None)

    return asyncio.run(run())


# Skor dikembalikan sesuai urutan passage yang dikirim.
def testScoresFollowPassageOrder():
    assert runScore(fakeLoader(), {"question": "q", "passages": ["ab", "a", "abc"]}) == {
        "scores": [2.0, 1.0, 3.0]
    }


# Model dilepas setelah idle dan dimuat lagi saat dipakai berikutnya.
def testModelIsReleasedAfterIdle(tmp_path, monkeypatch):
    import time

    import arunikaSidecar.reranker as reranker

    loads = []
    # Mencatat setiap muat model lalu mengembalikan encoder palsu.
    def fake(folder):
        loads.append(folder)
        return fakeEncoder()

    monkeypatch.setattr(reranker, "crossEncoder", fake)
    (tmp_path / "model.onnx").write_bytes(b"")
    loader = encoderLoader(tmp_path, idleSeconds=0.05)
    first = loader.get()
    assert loader.get() is first and len(loads) == 1
    deadline = time.monotonic() + 2
    while loader.encoder is not None and time.monotonic() < deadline:
        time.sleep(0.01)
    assert loader.encoder is None
    assert loader.get() is not first and len(loads) == 2


# Model yang belum terpasang menghasilkan error rerankerUnavailable.
def testMissingModelIsReported(tmp_path):
    with pytest.raises(rpcError) as raised:
        runScore(encoderLoader(tmp_path), {"question": "q", "passages": ["a"]})
    assert raised.value.kind == "rerankerUnavailable"


# Model asli menilai passage yang menjawab di atas passage yang tidak terkait.
@pytest.mark.skipif(
    not (rerankerDir / "model.onnx").is_file(), reason="reranker model not installed"
)
def testRealModelRanksTheAnsweringPassageFirst():
    passages = [
        "Kucing adalah hewan peliharaan yang suka tidur di siang hari.",
        "SMOTE membuat sampel sintetis kelas minoritas dengan interpolasi antar tetangga.",
        "Harga beras naik karena musim kemarau panjang.",
    ]
    question = "Bagaimana SMOTE membuat sampel baru?"
    params = {"question": question, "passages": passages}
    scores = runScore(encoderLoader(rerankerDir), params)["scores"]
    assert max(range(3), key=lambda index: scores[index]) == 1


# Pertanyaan yang lebih panjang dari batas token tetap dinilai, tidak gagal.
@pytest.mark.skipif(
    not (rerankerDir / "model.onnx").is_file(), reason="reranker model not installed"
)
def testQuestionLongerThanTheTokenLimitIsStillScored():
    question = "Bagaimana penelitian ini mencegah kebocoran data saat menerapkan SMOTE? " * 40
    params = {"question": question, "passages": ["SMOTE diterapkan hanya pada data latih."]}
    assert len(runScore(encoderLoader(rerankerDir), params)["scores"]) == 1
