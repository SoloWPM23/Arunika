# Arunika

[English](README.md)

Arunika dibangun di atas satu aturan: dokumen Anda tidak pernah keluar dari komputer Anda.

Arunika adalah aplikasi desktop untuk membaca, bertanya, dan merangkum dokumen milik Anda sendiri dengan model bahasa yang berjalan di komputer Anda. Konsepnya mengikuti NotebookLM. Anda membuat notebook, menambahkan sumber, lalu bertanya lewat chat yang menyertakan passage asli di balik setiap jawaban. Bedanya ada di tempat semua itu terjadi. File, indeks pencarian, dan setiap jawaban tetap berada di perangkat Anda, modelnya dijalankan LM Studio di komputer yang sama, dan Arunika tidak membuka koneksi ke internet.

Arunika ditujukan untuk mahasiswa dan peneliti yang ingin jawaban yang bisa ditelusuri sampai ke halaman sumbernya, dan untuk siapa pun yang memegang dokumen yang tidak boleh diunggah ke layanan pihak ketiga, seperti kontrak, laporan internal, atau dokumen pribadi.

## Status

Arunika masih dalam pengembangan aktif. Belum ada rilis maupun installer, jadi untuk sementara aplikasi dijalankan dari source.

Yang sudah berfungsi:

- Onboarding: memilih folder data, menghubungkan LM Studio, memilih chat model dan embedding model, lalu menambahkan sumber pertama.
- Notebook: membuat, mengganti nama, menyematkan, mencari, dan menghapus.
- Sumber: PDF (berbasis teks), DOCX, TXT, Markdown, EPUB, file HTML lokal, dan teks yang ditempel, sampai 300 sumber per notebook. Setiap sumber diproses di latar dan mendapat source guide singkat beserta topik utamanya.
- Source viewer: source guide, teks hasil ekstraksi, dan passage yang ditunjuk sitasi, lengkap dengan sorotannya.
- Chat: jawaban dengan sitasi bernomor yang bisa diklik, tampilan proses berpikir model yang bisa dibuka selama menjawab, Stop dan Regenerate, saran pertanyaan lanjutan, serta pengaturan gaya, panjang jawaban, dan bahasa output (Inggris atau Indonesia) per notebook.
- Notes: menulis catatan sendiri dalam Markdown, menyimpan jawaban chat beserta sitasinya, dan menjadikan catatan apa pun sebagai sumber.
- Laporan Studio: briefing doc, panduan belajar, atau laporan sesuai deskripsi Anda, dibuat di latar dari sumber yang dicentang dengan sitasi yang bisa diklik. Laporan bisa disalin atau di-export sebagai Markdown.
- Kendali LM Studio: Arunika bisa menyalakan server LM Studio saat dibuka, menjaga model tetap termuat, lalu melepasnya saat ditutup. Fitur ini bisa dimatikan di Settings > General.
- Antarmuka bahasa Inggris dan Indonesia, tema terang dan gelap.

Yang belum dibuat: bagian Studio lainnya (flashcard, quiz, mind map), export dan import notebook, serta installer Windows. Fitur yang direncanakan untuk versi berikutnya tampil di antarmuka dalam keadaan terkunci dengan label "Under development".

## Yang dibutuhkan

- Windows. macOS dan Linux belum didukung di versi ini.
- [LM Studio](https://lmstudio.ai) dengan server lokal yang menyala. Arunika sudah diuji dengan LM Studio 0.4.15.
- Chat model dan embedding model yang sudah diunduh di LM Studio. Arunika diuji dengan `google/gemma-4-e2b` untuk chat dan `text-embedding-nomic-embed-text-v1.5` untuk embedding.
- Target mesin v1 adalah RAM 8 GB dengan GPU.

## Menjalankan dari source

Pasang dulu:

- [Prasyarat Tauri untuk Windows](https://v2.tauri.app/start/prerequisites/) (Microsoft C++ Build Tools dan WebView2).
- Rust 1.90 atau lebih baru.
- Node.js (pengembangan memakai versi 22).
- Python 3.13 dan [uv](https://docs.astral.sh/uv/).

Lalu dari root repositori:

```
npm install
cd sidecar
uv sync
cd ..
npm run tauri dev
```

`uv sync` membuat `sidecar/.venv`, yang dipakai aplikasi untuk menjalankan sidecar Python selama pengembangan. Saat pertama dibuka, Arunika menanyakan lokasi penyimpanan data (bawaannya `%APPDATA%\Arunika`) dan membantu menghubungkan LM Studio.

## Menjalankan tes

```
npx tsc --noEmit
npm test

cd src-tauri
cargo test

cd ../sidecar
uv run pytest -q
uv run ruff check .
```

Tes yang membutuhkan LM Studio yang menyala dilewati secara bawaan.

## Struktur proyek

- `src/`: antarmuka React.
- `src-tauri/`: inti Rust. Bagian ini mengelola database, antrian job, retrieval, dan koneksi ke LM Studio.
- `sidecar/`: proses Python untuk parsing dokumen, chunking, dan pemanggilan model. Proses ini berkomunikasi dengan inti Rust hanya lewat stdin dan stdout, dan tidak membuka port jaringan.
- `eval/`: set evaluasi, berisi pertanyaan uji dan dokumen pihak ketiga untuk mengukur kualitas jawaban. `eval/runEval.mjs` menjalankannya terhadap build debug aplikasi; cara pakainya ada di komentar di awal file.

## Privasi

Arunika hanya terhubung ke URL LM Studio yang Anda atur, dan URL itu harus mengarah ke komputer ini atau jaringan lokal Anda. Arunika tidak mengirim telemetri, tidak memeriksa pembaruan, dan tidak memuat font atau aset dari internet. Notebook Anda disimpan di folder data yang Anda pilih saat onboarding.

## Kontribusi

Issue dan saran sangat diterima. Pull request belum diterima selama v1 masih dikembangkan.

## Lisensi

Copyright (C) 2026 SoloWPM23

Arunika adalah perangkat lunak bebas: Anda boleh mendistribusikan ulang dan/atau mengubahnya di bawah ketentuan GNU Affero General Public License versi 3 yang diterbitkan oleh Free Software Foundation. Teks lengkapnya ada di [LICENSE](LICENSE).

Beberapa file memakai lisensinya sendiri. Dokumen di `eval/fixtures/` adalah karya pihak ketiga, masing-masing dengan lisensi yang tercantum di [eval/fixtureSources.md](eval/fixtureSources.md); salah satunya hanya boleh dipakai untuk tujuan non-komersial. Tokenizer yang dibundel di `sidecar/arunikaSidecar/resources/` berlisensi Apache-2.0, sesuai catatan di README folder itu.
