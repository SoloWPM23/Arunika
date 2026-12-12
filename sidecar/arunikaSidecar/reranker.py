# Method RPC rerank.score: menilai ulang passage kandidat dengan cross-encoder ONNX di CPU.
import asyncio
import os
import threading
from pathlib import Path

import numpy as np
import onnxruntime
from tokenizers import Tokenizer

from arunikaSidecar.rpcServer import rpcServer
from arunikaSidecar.runtimeAdapter import runtimeError

# Folder model reranker yang dibundel.
rerankerDir = Path(__file__).parent / "resources" / "reranker"
# Panjang maksimum pasangan pertanyaan dan passage dalam token.
maxPairTokens = 512


# Cross-encoder ONNX beserta tokenizer-nya.
class crossEncoder:
    # Memuat model dan tokenizer dari satu folder.
    def __init__(self, folder: Path):
        options = onnxruntime.SessionOptions()
        options.intra_op_num_threads = max(1, min(4, os.cpu_count() or 1))
        self.session = onnxruntime.InferenceSession(
            str(folder / "model.onnx"), options, providers=["CPUExecutionProvider"]
        )
        self.tokenizer = Tokenizer.from_file(str(folder / "tokenizer.json"))
        self.tokenizer.enable_truncation(max_length=maxPairTokens, strategy="longest_first")

    # Menilai passage satu per satu tanpa padding agar cepat dan hemat memori.
    def score(self, question: str, passages: list[str]) -> list[float]:
        scores: list[float] = []
        for passage in passages:
            encoding = self.tokenizer.encode(question, passage)
            feed = {
                "input_ids": np.array([encoding.ids], dtype=np.int64),
                "attention_mask": np.array([encoding.attention_mask], dtype=np.int64),
            }
            scores.append(float(self.session.run(None, feed)[0][0, 0]))
        return scores


# Pemuat cross-encoder sekali per proses yang aman dipanggil dari beberapa thread.
class encoderLoader:
    # Membuat pemuat untuk folder model tertentu.
    def __init__(self, folder: Path):
        self.folder = folder
        self.lock = threading.Lock()
        self.encoder: crossEncoder | None = None

    # Mengembalikan cross-encoder, memuatnya saat pertama dipakai.
    def get(self) -> crossEncoder:
        with self.lock:
            if self.encoder is None:
                if not (self.folder / "model.onnx").is_file():
                    raise runtimeError("rerankerUnavailable", "the reranker model is not installed")
                self.encoder = crossEncoder(self.folder)
            return self.encoder


# Mendaftarkan method rerank.score.
def registerRerankHandlers(server: rpcServer, loader: encoderLoader | None = None) -> None:
    loader = loader or encoderLoader(rerankerDir)

    # Handler rerank.score yang menjalankan inferensi di thread terpisah.
    async def rerankScore(params: dict, context) -> dict:
        from arunikaSidecar.ingestHandlers import requireParams

        requireParams(params, "question", "passages")

        # Memuat model lalu menilai passage.
        def run() -> list[float]:
            return loader.get().score(params["question"], params["passages"])

        return {"scores": await asyncio.to_thread(run)}

    server.register("rerank.score", rerankScore)
