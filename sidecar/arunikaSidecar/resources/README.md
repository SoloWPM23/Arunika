# Resource sidecar

| File | Sumber | Lisensi |
|---|---|---|
| `nomicTokenizer.json` | `tokenizer.json` dari [nomic-ai/nomic-embed-text-v1.5](https://huggingface.co/nomic-ai/nomic-embed-text-v1.5), revisi `e9b6763023c676ca8431644204f50c2b100d9aab`, SHA-256 `d241a60d5e8f04cc1b2b3e9ef7a4921b27bf526d9f6050ab90f9267a1f9e5c66` | Apache-2.0 |

Tokenizer dipakai untuk mengukur panjang chunk dalam token model embedding (Architecture.md bagian 7.1). File dibundel agar sidecar tidak pernah mengunduh apa pun saat berjalan (NFR-SEC-01).
