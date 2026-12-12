# Membuat model reranker ONNX int8 untuk sidecar dari safetensors resmi pada revisi yang dikunci.
import argparse
import hashlib
import shutil
import tempfile
import urllib.request
from pathlib import Path

import numpy as np
import onnxruntime
import torch
from onnxruntime.quantization import QuantType, quantize_dynamic
from transformers import AutoModelForSequenceClassification, AutoTokenizer

# Repo model reranker di Hugging Face.
repoId = "cross-encoder/mmarco-mMiniLMv2-L12-H384-v1"
# Revisi repo yang dikunci.
revision = "1427fd652930e4ba29e8149678df786c240d8825"
# File sumber beserta SHA-256 yang diharapkan; None berarti file kecil tanpa hash LFS.
sourceFiles = {
    "model.safetensors": "5daeca2481a76b5976a2bdc32f0a78532b6716da4f8cd3ff59460ef8d2f359b4",
    "tokenizer.json": "62c24cdc13d4c9952d63718d6c9fa4c287974249e16b7ade6d5a85e7bbb75626",
    "config.json": None,
    "tokenizer_config.json": None,
    "special_tokens_map.json": None,
}
# Folder tujuan di dalam paket sidecar.
outputDir = Path(__file__).parents[1] / "arunikaSidecar" / "resources" / "reranker"
# Pasangan uji beserta penanda relevan untuk memeriksa hasil konversi.
checkPairs = [
    ("What does SMOTE stand for?", "SMOTE is Synthetic Minority Over-sampling Technique.", True),
    ("Berapa jumlah perusahaan?", "Dataset berisi 6.819 perusahaan, 220 bangkrut.", True),
    ("How many companies are there?", "Dataset berisi 6.819 perusahaan, 220 bangkrut.", True),
    ("What does SMOTE stand for?", "Random forests average many decision trees.", False),
    ("Berapa jumlah perusahaan?", "Hutan acak merata-ratakan banyak pohon keputusan.", False),
]


# Menghitung SHA-256 sebuah file.
def sha256Of(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as file:
        for block in iter(lambda: file.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


# Mengunduh file sumber ke folder, atau memakai folder lokal, lalu memeriksa hash-nya.
def fetchSources(folder: Path, localSource: Path | None) -> None:
    for name, expected in sourceFiles.items():
        target = folder / name
        if localSource is not None:
            shutil.copy(localSource / name, target)
        else:
            url = f"https://huggingface.co/{repoId}/resolve/{revision}/{name}"
            with urllib.request.urlopen(url) as response, target.open("wb") as file:
                shutil.copyfileobj(response, file)
        if expected is not None and sha256Of(target) != expected:
            raise SystemExit(f"{name}: SHA-256 does not match the pinned revision")


# Mengekspor ke ONNX, mengkuantisasi ke int8, lalu memastikan pasangan relevan tetap unggul.
def convert(source: Path, work: Path) -> None:
    model = AutoModelForSequenceClassification.from_pretrained(source, use_safetensors=True).eval()
    tokenizer = AutoTokenizer.from_pretrained(source)
    encoded = tokenizer(
        [question for question, _, _ in checkPairs],
        [passage for _, passage, _ in checkPairs],
        padding=True,
        truncation="only_second",
        max_length=512,
        return_tensors="pt",
    )
    inputs = {name: encoded[name] for name in ("input_ids", "attention_mask")}
    with torch.no_grad():
        reference = model(**inputs).logits[:, 0].numpy()
    fp32 = work / "fp32.onnx"
    torch.onnx.export(
        model,
        (encoded["input_ids"], encoded["attention_mask"]),
        str(fp32),
        input_names=["input_ids", "attention_mask"],
        output_names=["logits"],
        dynamic_axes={
            "input_ids": {0: "batch", 1: "sequence"},
            "attention_mask": {0: "batch", 1: "sequence"},
            "logits": {0: "batch"},
        },
        opset_version=17,
        dynamo=False,
    )
    quantized = work / "model.onnx"
    quantize_dynamic(str(fp32), str(quantized), weight_type=QuantType.QInt8)
    session = onnxruntime.InferenceSession(str(quantized), providers=["CPUExecutionProvider"])
    feed = {name: value.numpy() for name, value in inputs.items()}
    scores = session.run(None, feed)[0][:, 0]
    relevant = np.array([isRelevant for _, _, isRelevant in checkPairs])
    if scores[relevant].min() <= scores[~relevant].max():
        raise SystemExit(f"a relevant pair no longer outscores the unrelated ones: {scores}")
    outputDir.mkdir(parents=True, exist_ok=True)
    shutil.copy(quantized, outputDir / "model.onnx")
    shutil.copy(source / "tokenizer.json", outputDir / "tokenizer.json")
    print("reference", np.round(reference, 3), "int8", np.round(scores, 3))
    print("model.onnx", sha256Of(outputDir / "model.onnx"))


# Titik masuk: unduh atau salin sumber, konversi, lalu tulis ke folder resource sidecar.
def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--source", type=Path, help="folder with already downloaded source files")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as temporary:
        work = Path(temporary)
        fetchSources(work, args.source)
        convert(work, work)


if __name__ == "__main__":
    main()
