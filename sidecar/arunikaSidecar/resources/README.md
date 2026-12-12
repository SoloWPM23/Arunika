# Resource sidecar

| File | Sumber | Lisensi |
|---|---|---|
| `nomicTokenizer.json` | `tokenizer.json` dari [nomic-ai/nomic-embed-text-v1.5](https://huggingface.co/nomic-ai/nomic-embed-text-v1.5), revisi `e9b6763023c676ca8431644204f50c2b100d9aab`, SHA-256 `d241a60d5e8f04cc1b2b3e9ef7a4921b27bf526d9f6050ab90f9267a1f9e5c66` | Apache-2.0 |
| `reranker/model.onnx`, `reranker/tokenizer.json` | Dibuat dari [cross-encoder/mmarco-mMiniLMv2-L12-H384-v1](https://huggingface.co/cross-encoder/mmarco-mMiniLMv2-L12-H384-v1), revisi `1427fd652930e4ba29e8149678df786c240d8825`. Sumber: `model.safetensors` SHA-256 `5daeca2481a76b5976a2bdc32f0a78532b6716da4f8cd3ff59460ef8d2f359b4`. Hasil: `model.onnx` int8 SHA-256 `2c905c29cc8fe71636fae269e5aafe06e4b93f402e370b96f91e8091ca05029d` | Apache-2.0 |

`nomicTokenizer.json` dipakai untuk mengukur panjang chunk dalam token model embedding (Architecture.md bagian 7.1). File dibundel agar sidecar tidak pernah mengunduh apa pun saat berjalan (NFR-SEC-01).

Folder `reranker/` tidak disimpan di git karena ukurannya 135 MB. File di dalamnya dibuat ulang dengan `sidecar/tools/buildReranker.py` di venv terpisah yang memakai `sidecar/tools/rerankerRequirements.txt`:

```
python -m venv rerankerBuild
rerankerBuild\Scripts\pip install -r sidecar/tools/rerankerRequirements.txt
rerankerBuild\Scripts\python sidecar/tools/buildReranker.py
```

Skrip mengunduh safetensors pada revisi di atas, menolak file yang SHA-256-nya berbeda, mengonversinya ke ONNX int8, lalu memeriksa bahwa pasangan relevan tetap mendapat skor di atas pasangan yang tidak relevan. Dengan versi paket yang sama, `model.onnx` yang dihasilkan identik dengan SHA-256 di tabel. Aplikasi tidak pernah mengunduh model ini saat berjalan; file ikut dibundel di installer.
