<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="128" height="128" alt="Arunika icon: a woman's profile in front of a rising sun, on a dark green tile">
</p>

<h1 align="center">Arunika</h1>

<p align="center">
  <b>Read, question and study your own documents with a language model that runs on your computer.</b><br>
  Notebooks, cited answers, reports, flashcards, quizzes and mind maps, in a Windows desktop app.<br>
  Your files, the search index and every answer stay on your device.
</p>

<p align="center">
  <img alt="Platform: Windows 10 and 11" src="https://img.shields.io/badge/Windows-10%20%C2%B7%2011-2F6B5E?style=flat-square">
  <img alt="Runtime: LM Studio" src="https://img.shields.io/badge/runtime-LM%20Studio-2F6B5E?style=flat-square">
  <img alt="License: AGPL-3.0" src="https://img.shields.io/badge/license-AGPL--3.0-3a3a3a?style=flat-square">
  <img alt="Version 1.0.0" src="https://img.shields.io/badge/version-1.0.0-b7791f?style=flat-square">
</p>

<p align="center">
  <a href="README.id.md">Bahasa Indonesia</a>
</p>

<br>

<p align="center">
  <img src="readmeImages/chat.png" width="100%" alt="Arunika with a notebook of five sources about imbalanced data. The chat answers how SMOTE creates synthetic samples, with numbered citations, and the Studio panel lists Mind Map, Reports, Flashcards and Quiz">
  <br>
  <sub>A question answered from five sources, with a numbered citation after each claim. Model: Gemma 4 E2B in LM Studio.</sub>
</p>

> [!NOTE]
> **Arunika is built around one rule: your documents never leave your computer.** The idea follows NotebookLM: you put sources in a notebook and ask questions about them. The difference is where it happens. The model runs in LM Studio on the same machine, and Arunika itself opens no connection to the internet.

It is meant for students and researchers who want answers they can trace back to the page, and for anyone holding documents that should not be uploaded to a third-party service, such as contracts, internal reports or personal records.

<p align="center">
  <a href="#features">Features</a> ·
  <a href="#privacy">Privacy</a> ·
  <a href="#how-well-it-works">How well it works</a> ·
  <a href="#under-the-hood">Under the hood</a> ·
  <a href="#downloads">Downloads</a> ·
  <a href="#get-started">Get started</a> ·
  <a href="#license-and-credits">License</a>
</p>

<br>

<table>
  <tr>
    <td width="25%" valign="top">
      <h3>Answers you can check</h3>
      Every claim in an answer carries a number. Click it and the source opens at the passage behind it, highlighted.
    </td>
    <td width="25%" valign="top">
      <h3>Stays on your machine</h3>
      No account, no telemetry, no update checks. The only address Arunika talks to is the LM Studio server you set up.
    </td>
    <td width="25%" valign="top">
      <h3>Study from your sources</h3>
      Turn a notebook into a briefing doc, a study guide, flashcards, a quiz or a mind map, each written from the sources you select.
    </td>
    <td width="25%" valign="top">
      <h3>One file to move</h3>
      Export a whole notebook, with its sources, notes and Studio outputs, as a single <code>.arunika</code> file and import it on another computer.
    </td>
  </tr>
</table>

<br>

## Features

Every screenshot below is the app running on a debug build, with a notebook of openly licensed papers. The sources are credited at the end of this page.

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="readmeImages/citation.png" width="100%" alt="The source viewer open on imbalancedDataCaseStudy.pdf next to the chat. The passage cited as number 1 is highlighted and labeled Cited in the answer">
      <br>
      <sub>Clicking citation 1 opens the PDF at the cited passage.</sub>
      <h3>Chat that shows its work</h3>
      Answers cite numbered passages from your sources. You can follow the model's reasoning while it answers, stop it, regenerate, or pick one of the suggested follow-up questions.
      <br><br>
      Each notebook keeps its own settings for answer style, length and output language (English or Indonesian). Any answer can be saved as a note, citations included.
    </td>
    <td width="50%" valign="top">
      <img src="readmeImages/report.png" width="100%" alt="A Briefing doc titled Handling Class Imbalance in Machine Learning, generated from 5 sources, with an executive summary and key themes that carry citation numbers">
      <br>
      <sub>A briefing doc written from five sources in the background.</sub>
      <h3>Reports from what you selected</h3>
      Ask for a briefing doc, a study guide, or a report you describe yourself. Arunika writes it in the background from the sources you tick, with citations you can click.
      <br><br>
      Copy a report or export it as Markdown.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="readmeImages/flashcards.png" width="100%" alt="Card 1 of 20 in a flashcard deck, turned to the answer side, with Previous, Show question and Next buttons and an Explain this in chat link">
      <br>
      <sub>A deck of 20 cards. Space flips the card.</sub>
      <h3>Flashcards</h3>
      Decks generated from your sources, with the number of cards and the difficulty you choose. Mark the cards you already know, and send any card to the chat when you want it explained.
    </td>
    <td width="50%" valign="top">
      <img src="readmeImages/quiz.png" width="100%" alt="Question 1 of 10 in a quiz. Answer D is marked Correct, and a Why box explains the answer with a citation">
      <br>
      <sub>Each answer comes with a short explanation and its source.</sub>
      <h3>Quizzes</h3>
      Multiple-choice questions written from your sources. Arunika keeps your score as you go and explains every answer with a citation.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="readmeImages/mindMap.png" width="100%" alt="A mind map with Data Processing Techniques at the root and five topics. Resampling Methods and Evaluation Metrics are expanded into subtopics">
      <br>
      <sub>Two topics expanded. Double-click a topic to ask about it in the chat.</sub>
      <h3>Mind maps</h3>
      The main topics of your sources as a tree you can expand, zoom and move around with the keyboard. Export it as a PNG.
    </td>
    <td width="50%" valign="top">
      <img src="readmeImages/share.png" width="100%" alt="The Share and export dialog with Notebook file (.arunika) selected at 4.9 MB, an option to include the search index, two options marked as not available yet, and a note that the file is not encrypted">
      <br>
      <sub>Exporting a notebook. Options in grey are not built yet.</sub>
      <h3>Export and import</h3>
      A <code>.arunika</code> file holds one notebook. Include the search index to skip re-indexing on a computer that uses the same embedding model. On import, Arunika checks every file in the archive against its checksum before it touches your data.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="readmeImages/chatDark.png" width="100%" alt="The same chat in the dark theme, with three suggested follow-up questions under the answer">
      <br>
      <sub>The dark theme, with suggested follow-up questions.</sub>
      <h3>Built for long reading sessions</h3>
      Light and dark themes, an English and an Indonesian interface, side panels that fold away when you need room, and keyboard shortcuts listed in Settings.
    </td>
    <td width="50%" valign="top">
      <h3>Sources</h3>
      PDF (text-based), DOCX, TXT, Markdown, EPUB, local HTML files and pasted text, up to 300 sources per notebook. Each source is processed in the background and gets a short guide with its main topics. Your own notes, written in Markdown, can become sources too.
      <h3>LM Studio, handled for you</h3>
      Arunika can start the LM Studio server, load your models when it opens and unload them when it closes. Turn this off in Settings if you prefer to manage LM Studio yourself.
      <h3>Your data folder, your choice</h3>
      Pick where notebooks are stored during setup, and move the whole folder later from Settings. Arunika copies it, verifies the copy, and only then switches over.
    </td>
  </tr>
</table>

<br>

## Privacy

- Arunika connects only to the LM Studio address you configure, and that address must be on this computer or your local network.
- It sends no telemetry, checks for no updates, and loads no fonts or other assets from the internet. Its window cannot reach the internet either: a strict Content Security Policy blocks every outside address.
- Document parsing runs in a separate Python process that talks to the app over standard input and output. It opens no network port.
- The reranker model that orders search results ships with the app and is never downloaded at runtime.
- Notebooks live in the data folder you choose. By default that is `%APPDATA%\Arunika`. Arunika does not encrypt this folder or exported `.arunika` files; turn on BitLocker or Device encryption in Windows if you need that.
- The window is drawn by WebView2, a Windows component from Microsoft. Arunika turns off the WebView2 features that reach the internet (component updates, background networking, SmartScreen). The WebView2 runtime itself may still send diagnostic data to Microsoft according to your Windows privacy settings (Settings > Privacy & security > Diagnostics & feedback). Microsoft describes this as performance and reliability data, and it offers apps no way to switch it off.

## How well it works

Measured on 16 December 2026 with the installed 1.0.0 release on one test machine (Intel i5-13500HX, 16 GB RAM, RTX 4050 Laptop GPU), `google/gemma-4-e2b` for chat and `text-embedding-bge-m3` for embeddings.

| What | Result | Target |
|---|---|---|
| First token after asking a question (median of 5) | 1.7 s | 3 s |
| First token of the answer itself, after the reasoning (median of 5) | 10.8 s | 15 s |
| 54-page PDF ready to search | 2.7 s | 60 s |
| Report from 7 sources | 56.2 s | 90 s |
| Search across 300 sources (30,000 passages) | 109 to 180 ms | 300 ms |
| Memory of Arunika, its web view and its sidecar, idle | 171 to 222 MB | 300 MB |

On a set of 51 test questions over four documents, 78.6% of the answerable questions got an answer containing every expected key fact, and every question outside the sources was declined. Citations are the weak spot: only 36.4% of citations pointed to a passage the test set lists for that question, so check the passages before you rely on an answer. All 15 Studio test runs (flashcards, quiz and mind map) produced valid output on the first attempt.

The scripts are in [`eval/`](eval/): `runBenchmark.mjs` for speed, `runEval.mjs` for answer quality and `measureMemory.py` for memory.

## Under the hood

- **Tauri 2 and Rust** hold the core: the SQLite database, the background job queue, retrieval, and the connection to LM Studio.
- **Hybrid search** combines vector search (sqlite-vec) with full-text search (FTS5, BM25) through reciprocal rank fusion. A small multilingual cross-encoder (mMiniLM, ONNX int8) then reranks the best passages.
- **A Python sidecar** parses documents, splits them into passages and calls the model. It talks to the Rust core over JSON-RPC on stdin and stdout.
- **React 19 and TypeScript** draw the interface.
- **Tests:** 189 Rust tests, 123 interface tests and 82 sidecar tests. Tests that need a running LM Studio are skipped by default.

```
src/          React interface
src-tauri/    Rust core
sidecar/      Python sidecar for parsing and model calls
eval/         speed and quality evaluation, with test documents
```

## Get started

You need:

- Windows 10 or 11 (64-bit), at least 8 GB of RAM, and a GPU for LM Studio.
- [LM Studio](https://lmstudio.ai) with its local server enabled. Arunika is tested with LM Studio 0.4.15.
- A chat model and an embedding model downloaded in LM Studio. Arunika is tested with `google/gemma-4-e2b` and `text-embedding-bge-m3`.

To run from source, install the [Tauri prerequisites for Windows](https://v2.tauri.app/start/prerequisites/) (Microsoft C++ Build Tools and WebView2), Rust 1.90 or newer, Node.js 22, Python 3.13 and [uv](https://docs.astral.sh/uv/). Then, from the repository root:

```
npm install
cd sidecar
uv sync
cd ..
```

The reranker model is not stored in git because it is 135 MB. Build it once in its own environment:

```
python -m venv rerankerBuild
rerankerBuild\Scripts\pip install -r sidecar/tools/rerankerRequirements.txt
rerankerBuild\Scripts\python sidecar/tools/buildReranker.py
```

The script downloads a pinned revision of the model, rejects it if the checksum differs, and converts it to ONNX. See [`sidecar/arunikaSidecar/resources/README.md`](sidecar/arunikaSidecar/resources/README.md) for the details. Then start the app:

```
npm run tauri dev
```

On first launch Arunika asks where to store your data, connects to LM Studio, and helps you pick your models.

To build the Windows installer (the sidecar is packed with PyInstaller first, so the installer needs no Python on the target computer):

```
npm run installer
```

The installer is written to `src-tauri/target/release/bundle/nsis/`.

To run the tests:

```
npx tsc --noEmit
npm test

cd src-tauri
cargo test

cd ../sidecar
uv run pytest -q
uv run ruff check .
```

## Downloads

Arunika 1.0.0 ships as one Windows installer, `Arunika_1.0.0_x64-setup.exe` (about 126 MB). Download it from the [v1.0.0 release](https://github.com/SoloWPM23/Arunika/releases/tag/v1.0.0), or build it yourself with `npm run installer` as described under [Get started](#get-started).

- It installs for your user only, into `%LOCALAPPDATA%\Arunika`, without administrator rights, and adds Start Menu and Desktop shortcuts.
- It brings its own Python, so the computer does not need one. You still need LM Studio and the two models listed under [Get started](#get-started).
- The installer is not code-signed yet, so Windows may show "Windows protected your PC". Choose More info, then Run anyway.
- If WebView2 is missing (rare on Windows 10 and 11), the installer downloads it from Microsoft once.
- Double-clicking a `.arunika` file opens Arunika at the Import dialog.
- Uninstalling removes the program but keeps your notebooks. The uninstaller's "Delete the application data" option also removes Arunika's settings and WebView2 cache (the `com.arunika.app` folders), never the notebook folder.

> [!IMPORTANT]
> **Status:** Arunika 1.0.0 was released on 19 December 2026 and has been tested on one machine; a test on a second computer is planned. It runs on Windows only. The models it is tested with are small enough for an 8 GB laptop, and small models make mistakes: always open the cited passages before you trust an answer. Features planned for later versions appear in the interface as locked and marked "Under development". Issues and suggestions are welcome; pull requests are not accepted while version 1 is in development.

---

## License and credits

Copyright (C) 2026 SoloWPM23

Arunika is free software: you can redistribute it and/or modify it under the terms of the GNU Affero General Public License as published by the Free Software Foundation, version 3. See [LICENSE](LICENSE) for the full text.

Some files keep their own licenses:

- The documents in `eval/fixtures/` and `eval/benchmarkFixtures/` are third-party works, each under the license listed in [eval/fixtureSources.md](eval/fixtureSources.md). One of them is licensed for non-commercial use only.
- The bundled tokenizer and the reranker model built from [cross-encoder/mmarco-mMiniLMv2-L12-H384-v1](https://huggingface.co/cross-encoder/mmarco-mMiniLMv2-L12-H384-v1) are Apache-2.0, as listed in [`sidecar/arunikaSidecar/resources/README.md`](sidecar/arunikaSidecar/resources/README.md).

The screenshots show text from these sources, and the Studio outputs in them were generated from the same sources:

- Jafarigol, Trafalis and Mohammadi, [A Review of Machine Learning Techniques in Imbalanced Data and Future Trends](https://arxiv.org/abs/2310.07917), CC BY 4.0.
- Rawat and Mishra, [Review of Methods for Handling Class-Imbalanced in Classification Problems](https://arxiv.org/abs/2211.05456), CC BY 4.0.
- Danquah, [Handling Imbalanced Data: A Case Study for Binary Class Problems](https://arxiv.org/abs/2010.04326), CC BY 4.0.
- Wikipedia contributors, [Random forest](https://en.wikipedia.org/w/index.php?title=Random_forest&oldid=1373673788), CC BY-SA 4.0.
- Soesanto and Fibriani, [Analyzing the Impact of SMOTE on Predictive Performance and Random Forest Feature Importance Stability in Financial Distress Prediction](https://doi.org/10.32520/stmsi.v15i10.6935), CC BY-SA 4.0.

Because two of these sources are CC BY-SA 4.0, the screenshots in [`readmeImages/`](readmeImages/) are shared under CC BY-SA 4.0 as well.

<sub>NotebookLM is a trademark of Google LLC. Arunika is an independent project and is not affiliated with, sponsored by or endorsed by Google or by the makers of LM Studio. The names are used only to describe what Arunika works with or resembles.</sub>
