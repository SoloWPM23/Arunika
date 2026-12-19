<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="128" height="128" alt="Ikon Arunika: profil wajah perempuan di depan matahari terbit, di atas petak hijau tua">
</p>

<h1 align="center">Arunika</h1>

<p align="center">
  <b>Baca, tanyai, dan pelajari dokumen Anda sendiri dengan model bahasa yang berjalan di komputer Anda.</b><br>
  Notebook, jawaban bersitasi, laporan, flashcard, kuis, dan mind map, dalam satu aplikasi desktop Windows.<br>
  File, indeks pencarian, dan setiap jawaban tetap berada di perangkat Anda.
</p>

<p align="center">
  <img alt="Platform: Windows 10 dan 11" src="https://img.shields.io/badge/Windows-10%20%C2%B7%2011-2F6B5E?style=flat-square">
  <img alt="Runtime: LM Studio" src="https://img.shields.io/badge/runtime-LM%20Studio-2F6B5E?style=flat-square">
  <img alt="Lisensi: AGPL-3.0" src="https://img.shields.io/badge/lisensi-AGPL--3.0-3a3a3a?style=flat-square">
  <img alt="Versi 1.0.0" src="https://img.shields.io/badge/versi-1.0.0-b7791f?style=flat-square">
</p>

<p align="center">
  <a href="README.md">English</a>
</p>

<br>

<p align="center">
  <img src="readmeImages/chat.png" width="100%" alt="Arunika dengan notebook berisi lima sumber tentang data tidak seimbang. Chat menjawab bagaimana SMOTE membuat sampel sintetis, dengan sitasi bernomor, dan panel Studio menampilkan Mind Map, Reports, Flashcards, dan Quiz">
  <br>
  <sub>Pertanyaan yang dijawab dari lima sumber, dengan sitasi bernomor di setiap klaim. Model: Gemma 4 E2B di LM Studio.</sub>
</p>

> [!NOTE]
> **Arunika dibangun di atas satu aturan: dokumen Anda tidak pernah keluar dari komputer Anda.** Konsepnya mengikuti NotebookLM: Anda memasukkan sumber ke notebook lalu bertanya tentang isinya. Bedanya ada di tempat semua itu terjadi. Modelnya dijalankan LM Studio di komputer yang sama, dan Arunika sendiri tidak membuka koneksi ke internet.

Arunika ditujukan untuk mahasiswa dan peneliti yang ingin jawaban yang bisa ditelusuri sampai ke halaman sumbernya, dan untuk siapa pun yang memegang dokumen yang tidak boleh diunggah ke layanan pihak ketiga, seperti kontrak, laporan internal, atau dokumen pribadi.

<p align="center">
  <a href="#fitur">Fitur</a> ·
  <a href="#privasi">Privasi</a> ·
  <a href="#seberapa-baik-hasilnya">Hasil uji</a> ·
  <a href="#cara-kerjanya">Cara kerjanya</a> ·
  <a href="#unduhan">Unduhan</a> ·
  <a href="#mulai-menjalankan">Mulai menjalankan</a> ·
  <a href="#lisensi-dan-kredit">Lisensi</a>
</p>

<br>

<table>
  <tr>
    <td width="25%" valign="top">
      <h3>Jawaban yang bisa dicek</h3>
      Setiap klaim dalam jawaban membawa nomor. Klik nomornya, dan sumber terbuka di passage yang menjadi dasarnya, lengkap dengan sorotan.
    </td>
    <td width="25%" valign="top">
      <h3>Tetap di komputer Anda</h3>
      Tanpa akun, tanpa telemetri, tanpa pemeriksaan update. Satu-satunya alamat yang dihubungi Arunika adalah server LM Studio yang Anda atur.
    </td>
    <td width="25%" valign="top">
      <h3>Belajar dari sumber Anda</h3>
      Ubah notebook menjadi briefing doc, study guide, flashcard, kuis, atau mind map, masing-masing ditulis dari sumber yang Anda pilih.
    </td>
    <td width="25%" valign="top">
      <h3>Satu file untuk dipindahkan</h3>
      Ekspor satu notebook utuh, beserta sumber, catatan, dan hasil Studio, sebagai satu file <code>.arunika</code>, lalu impor di komputer lain.
    </td>
  </tr>
</table>

<br>

## Fitur

Semua screenshot di bawah adalah aplikasi yang sedang berjalan di build debug, dengan notebook berisi paper berlisensi terbuka. Sumbernya dicantumkan di akhir halaman ini.

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="readmeImages/citation.png" width="100%" alt="Penampil sumber terbuka di imbalancedDataCaseStudy.pdf di samping chat. Passage yang dikutip sebagai nomor 1 disorot dan diberi label Cited in the answer">
      <br>
      <sub>Mengklik sitasi 1 membuka PDF tepat di passage yang dikutip.</sub>
      <h3>Chat yang menunjukkan dasarnya</h3>
      Jawaban mengutip passage bernomor dari sumber Anda. Anda bisa mengikuti penalaran model selama ia menjawab, menghentikannya, membuat ulang jawaban, atau memilih salah satu saran pertanyaan lanjutan.
      <br><br>
      Setiap notebook menyimpan pengaturannya sendiri untuk gaya jawaban, panjang, dan bahasa output (Inggris atau Indonesia). Jawaban apa pun bisa disimpan sebagai catatan, beserta sitasinya.
    </td>
    <td width="50%" valign="top">
      <img src="readmeImages/report.png" width="100%" alt="Briefing doc berjudul Handling Class Imbalance in Machine Learning yang dibuat dari 5 sumber, dengan ringkasan eksekutif dan tema utama yang membawa nomor sitasi">
      <br>
      <sub>Briefing doc yang ditulis di latar dari lima sumber.</sub>
      <h3>Laporan dari sumber yang dipilih</h3>
      Minta briefing doc, study guide, atau laporan yang Anda deskripsikan sendiri. Arunika menulisnya di latar dari sumber yang Anda centang, dengan sitasi yang bisa diklik.
      <br><br>
      Laporan bisa disalin atau diekspor sebagai Markdown.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="readmeImages/flashcards.png" width="100%" alt="Kartu 1 dari 20 dalam deck flashcard, sisi jawaban, dengan tombol Previous, Show question, dan Next serta tautan Explain this in chat">
      <br>
      <sub>Deck berisi 20 kartu. Tombol Space membalik kartu.</sub>
      <h3>Flashcard</h3>
      Deck yang dibuat dari sumber Anda, dengan jumlah kartu dan tingkat kesulitan yang bisa dipilih. Tandai kartu yang sudah Anda kuasai, dan kirim kartu mana pun ke chat saat Anda ingin penjelasannya.
    </td>
    <td width="50%" valign="top">
      <img src="readmeImages/quiz.png" width="100%" alt="Pertanyaan 1 dari 10 dalam kuis. Jawaban D ditandai Correct, dan kotak Why menjelaskan jawabannya dengan sitasi">
      <br>
      <sub>Setiap jawaban disertai penjelasan singkat dan sumbernya.</sub>
      <h3>Kuis</h3>
      Soal pilihan ganda yang ditulis dari sumber Anda. Arunika mencatat skor selama Anda mengerjakan dan menjelaskan setiap jawaban dengan sitasi.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="readmeImages/mindMap.png" width="100%" alt="Mind map dengan Data Processing Techniques sebagai akar dan lima topik. Resampling Methods dan Evaluation Metrics dibuka menjadi subtopik">
      <br>
      <sub>Dua topik dibuka. Klik dua kali sebuah topik untuk menanyakannya di chat.</sub>
      <h3>Mind map</h3>
      Topik utama sumber Anda sebagai pohon yang bisa dibuka, di-zoom, dan dijelajahi dengan keyboard. Ekspor sebagai PNG.
    </td>
    <td width="50%" valign="top">
      <img src="readmeImages/share.png" width="100%" alt="Dialog Share and export dengan Notebook file (.arunika) terpilih sebesar 4.9 MB, opsi menyertakan indeks pencarian, dua opsi yang ditandai belum tersedia, dan catatan bahwa file tidak dienkripsi">
      <br>
      <sub>Mengekspor notebook. Opsi berwarna abu-abu belum dibuat.</sub>
      <h3>Ekspor dan impor</h3>
      Satu file <code>.arunika</code> berisi satu notebook. Sertakan indeks pencarian agar komputer lain yang memakai model embedding yang sama tidak perlu mengindeks ulang. Saat impor, Arunika mencocokkan setiap file di arsip dengan checksum-nya sebelum menyentuh data Anda.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="readmeImages/chatDark.png" width="100%" alt="Chat yang sama dalam tema gelap, dengan tiga saran pertanyaan lanjutan di bawah jawaban">
      <br>
      <sub>Tema gelap, dengan saran pertanyaan lanjutan.</sub>
      <h3>Nyaman untuk membaca lama</h3>
      Tema terang dan gelap, antarmuka bahasa Inggris dan Indonesia, panel samping yang bisa dilipat saat Anda butuh ruang, dan shortcut keyboard yang tercantum di Settings.
    </td>
    <td width="50%" valign="top">
      <h3>Sumber</h3>
      PDF (berbasis teks), DOCX, TXT, Markdown, EPUB, file HTML lokal, dan teks yang ditempel, sampai 300 sumber per notebook. Setiap sumber diproses di latar dan mendapat panduan singkat berisi topik utamanya. Catatan Anda sendiri, yang ditulis dalam Markdown, juga bisa dijadikan sumber.
      <h3>LM Studio diurus untuk Anda</h3>
      Arunika bisa menyalakan server LM Studio, memuat model saat aplikasi dibuka, dan melepasnya saat ditutup. Matikan di Settings jika Anda lebih suka mengatur LM Studio sendiri.
      <h3>Folder data pilihan Anda</h3>
      Pilih tempat penyimpanan notebook saat setup, dan pindahkan seluruh foldernya nanti dari Settings. Arunika menyalinnya, memeriksa salinannya, lalu baru beralih.
    </td>
  </tr>
</table>

<br>

## Privasi

- Arunika hanya terhubung ke alamat LM Studio yang Anda atur, dan alamat itu harus berada di komputer ini atau di jaringan lokal Anda.
- Arunika tidak mengirim telemetri, tidak memeriksa update, dan tidak memuat font atau aset lain dari internet. Jendelanya pun tidak bisa menjangkau internet: Content Security Policy yang ketat memblokir semua alamat luar.
- Parsing dokumen berjalan di proses Python terpisah yang berkomunikasi dengan aplikasi lewat standard input dan output. Proses itu tidak membuka port jaringan.
- Model reranker yang mengurutkan hasil pencarian ikut dibundel di aplikasi dan tidak pernah diunduh saat berjalan.
- Notebook disimpan di folder data yang Anda pilih. Default-nya `%APPDATA%\Arunika`. Arunika tidak mengenkripsi folder ini maupun file `.arunika` hasil export; aktifkan BitLocker atau Device encryption di Windows jika Anda membutuhkannya.
- Jendela Arunika digambar oleh WebView2, komponen Windows buatan Microsoft. Arunika mematikan fitur WebView2 yang menghubungi internet (pembaruan komponen, jaringan latar, SmartScreen). Runtime WebView2 sendiri tetap bisa mengirim data diagnostik ke Microsoft sesuai pengaturan privasi Windows Anda (Settings > Privacy & security > Diagnostics & feedback). Microsoft menyebutnya data kinerja dan keandalan, dan tidak menyediakan cara bagi aplikasi untuk mematikannya.

## Seberapa baik hasilnya

Diukur pada 16 Desember 2026 dengan Arunika 1.0.0 hasil instal di satu mesin uji (Intel i5-13500HX, RAM 16 GB, GPU RTX 4050 Laptop), `google/gemma-4-e2b` untuk chat, dan `text-embedding-bge-m3` untuk embedding.

| Yang diukur | Hasil | Target |
|---|---|---|
| Token pertama setelah bertanya (median dari 5) | 1,7 detik | 3 detik |
| Token pertama jawaban itu sendiri, setelah penalaran (median dari 5) | 10,8 detik | 15 detik |
| PDF 54 halaman siap dicari | 2,7 detik | 60 detik |
| Laporan dari 7 sumber | 56,2 detik | 90 detik |
| Pencarian di 300 sumber (30.000 passage) | 109 sampai 180 ms | 300 ms |
| Memori Arunika, web view, dan sidecar-nya saat idle | 171 sampai 222 MB | 300 MB |

Pada 51 pertanyaan uji atas empat dokumen, 78,6% pertanyaan yang bisa dijawab mendapat jawaban yang memuat semua fakta kunci yang diharapkan, dan setiap pertanyaan di luar isi sumber ditolak. Sitasi masih menjadi titik lemah: hanya 36,4% sitasi yang menunjuk ke passage yang tercantum di set uji untuk pertanyaan itu, jadi periksa passage-nya sebelum Anda mengandalkan sebuah jawaban. Ke-15 uji Studio (flashcard, kuis, dan mind map) menghasilkan output yang valid pada percobaan pertama.

Skripnya ada di [`eval/`](eval/): `runBenchmark.mjs` untuk kecepatan, `runEval.mjs` untuk kualitas jawaban, dan `measureMemory.py` untuk memori.

## Cara kerjanya

- **Tauri 2 dan Rust** memegang inti aplikasi: database SQLite, antrean job di latar, retrieval, dan koneksi ke LM Studio.
- **Pencarian hybrid** menggabungkan pencarian vektor (sqlite-vec) dan pencarian teks penuh (FTS5, BM25) dengan reciprocal rank fusion. Cross-encoder multibahasa yang kecil (mMiniLM, ONNX int8) lalu mengurutkan ulang passage terbaik.
- **Sidecar Python** mem-parsing dokumen, memecahnya menjadi passage, dan memanggil model. Sidecar berkomunikasi dengan inti Rust lewat JSON-RPC di stdin dan stdout.
- **React 19 dan TypeScript** menggambar antarmuka.
- **Tes:** 189 tes Rust, 123 tes antarmuka, dan 82 tes sidecar. Tes yang membutuhkan LM Studio yang sedang berjalan dilewati secara default.

```
src/          antarmuka React
src-tauri/    inti Rust
sidecar/      sidecar Python untuk parsing dan pemanggilan model
eval/         evaluasi kecepatan dan kualitas, beserta dokumen uji
```

## Mulai menjalankan

Yang dibutuhkan:

- Windows 10 atau 11 (64-bit), RAM minimal 8 GB, dan GPU untuk LM Studio.
- [LM Studio](https://lmstudio.ai) dengan server lokal aktif. Arunika diuji dengan LM Studio 0.4.15.
- Chat model dan embedding model yang sudah diunduh di LM Studio. Arunika diuji dengan `google/gemma-4-e2b` dan `text-embedding-bge-m3`.

Untuk menjalankan dari source, pasang [prasyarat Tauri untuk Windows](https://v2.tauri.app/start/prerequisites/) (Microsoft C++ Build Tools dan WebView2), Rust 1.90 atau lebih baru, Node.js 22, Python 3.13, dan [uv](https://docs.astral.sh/uv/). Lalu, dari root repository:

```
npm install
cd sidecar
uv sync
cd ..
```

Model reranker tidak disimpan di git karena ukurannya 135 MB. Buat sekali di environment tersendiri:

```
python -m venv rerankerBuild
rerankerBuild\Scripts\pip install -r sidecar/tools/rerankerRequirements.txt
rerankerBuild\Scripts\python sidecar/tools/buildReranker.py
```

Skrip ini mengunduh model pada revisi yang dikunci, menolaknya jika checksum-nya berbeda, lalu mengonversinya ke ONNX. Detailnya ada di [`sidecar/arunikaSidecar/resources/README.md`](sidecar/arunikaSidecar/resources/README.md). Setelah itu jalankan aplikasi:

```
npm run tauri dev
```

Saat pertama dibuka, Arunika menanyakan tempat penyimpanan data, menghubungkan LM Studio, dan membantu Anda memilih model.

Untuk membuat installer Windows (sidecar dikemas dulu dengan PyInstaller, sehingga komputer tujuan tidak butuh Python):

```
npm run installer
```

Installer ditulis ke `src-tauri/target/release/bundle/nsis/`.

Untuk menjalankan tes:

```
npx tsc --noEmit
npm test

cd src-tauri
cargo test

cd ../sidecar
uv run pytest -q
uv run ruff check .
```

## Unduhan

Arunika 1.0.0 tersedia sebagai satu installer Windows, `Arunika_1.0.0_x64-setup.exe` (sekitar 126 MB). Unduh dari [release v1.0.0](https://github.com/SoloWPM23/Arunika/releases/tag/v1.0.0), atau buat sendiri dengan `npm run installer` seperti dijelaskan di [Mulai menjalankan](#mulai-menjalankan).

- Dipasang hanya untuk pengguna Anda, ke `%LOCALAPPDATA%\Arunika`, tanpa hak administrator, dengan shortcut di Start Menu dan Desktop.
- Membawa Python sendiri, jadi komputer tidak perlu memilikinya. LM Studio dan dua model di [Mulai menjalankan](#mulai-menjalankan) tetap dibutuhkan.
- Installer belum ditandatangani, jadi Windows mungkin menampilkan "Windows protected your PC". Pilih More info, lalu Run anyway.
- Jika WebView2 belum ada (jarang di Windows 10 dan 11), installer mengunduhnya sekali dari Microsoft.
- Klik dua kali file `.arunika` membuka Arunika di dialog Import.
- Uninstall menghapus program tetapi tidak menghapus notebook Anda. Opsi "Delete the application data" di uninstaller ikut menghapus pengaturan Arunika dan cache WebView2 (folder `com.arunika.app`), tidak pernah folder notebook.

> [!IMPORTANT]
> **Status:** Arunika 1.0.0 dirilis pada 19 Desember 2026 dan baru diuji di satu mesin; uji di komputer kedua sudah direncanakan. Aplikasi ini hanya berjalan di Windows. Model yang dipakai untuk pengujian cukup kecil untuk laptop dengan RAM 8 GB, dan model kecil bisa salah: selalu buka passage yang dikutip sebelum memercayai sebuah jawaban. Fitur untuk versi berikutnya tampil di antarmuka dalam keadaan terkunci dengan label "Under development". Issue dan saran dipersilakan; pull request belum diterima selama versi 1 masih dikembangkan.

---

## Lisensi dan kredit

Copyright (C) 2026 SoloWPM23

Arunika adalah perangkat lunak bebas: Anda boleh mendistribusikan ulang dan/atau mengubahnya di bawah ketentuan GNU Affero General Public License versi 3 yang diterbitkan oleh Free Software Foundation. Lihat [LICENSE](LICENSE) untuk teks lengkapnya.

Beberapa file memakai lisensinya sendiri:

- Dokumen di `eval/fixtures/` dan `eval/benchmarkFixtures/` adalah karya pihak ketiga, masing-masing di bawah lisensi yang tercantum di [eval/fixtureSources.md](eval/fixtureSources.md). Salah satunya hanya boleh dipakai untuk tujuan non-komersial.
- Tokenizer yang dibundel dan model reranker yang dibuat dari [cross-encoder/mmarco-mMiniLMv2-L12-H384-v1](https://huggingface.co/cross-encoder/mmarco-mMiniLMv2-L12-H384-v1) berlisensi Apache-2.0, sesuai daftar di [`sidecar/arunikaSidecar/resources/README.md`](sidecar/arunikaSidecar/resources/README.md).

Screenshot menampilkan teks dari sumber berikut, dan hasil Studio di dalamnya dibuat dari sumber yang sama:

- Jafarigol, Trafalis, dan Mohammadi, [A Review of Machine Learning Techniques in Imbalanced Data and Future Trends](https://arxiv.org/abs/2310.07917), CC BY 4.0.
- Rawat dan Mishra, [Review of Methods for Handling Class-Imbalanced in Classification Problems](https://arxiv.org/abs/2211.05456), CC BY 4.0.
- Danquah, [Handling Imbalanced Data: A Case Study for Binary Class Problems](https://arxiv.org/abs/2010.04326), CC BY 4.0.
- Kontributor Wikipedia, [Random forest](https://en.wikipedia.org/w/index.php?title=Random_forest&oldid=1373673788), CC BY-SA 4.0.
- Soesanto dan Fibriani, [Analyzing the Impact of SMOTE on Predictive Performance and Random Forest Feature Importance Stability in Financial Distress Prediction](https://doi.org/10.32520/stmsi.v15i10.6935), CC BY-SA 4.0.

Karena dua sumber di atas berlisensi CC BY-SA 4.0, screenshot di [`readmeImages/`](readmeImages/) juga dibagikan di bawah CC BY-SA 4.0.

<sub>NotebookLM adalah merek dagang Google LLC. Arunika adalah proyek independen dan tidak berafiliasi dengan, disponsori, atau didukung oleh Google maupun pembuat LM Studio. Nama-nama tersebut hanya dipakai untuk menjelaskan apa yang bekerja bersama Arunika atau yang menjadi acuannya.</sub>
