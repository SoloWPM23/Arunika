# Arunika

[Bahasa Indonesia](README.id.md)

Arunika is built around one rule: your documents never leave your computer.

It is a desktop app for reading, questioning, and summarizing your own documents with a language model that runs on your machine. The idea follows NotebookLM. You create a notebook, add sources, and ask questions in a chat that cites the exact passage behind every answer. The difference is where everything happens. Your files, the search index, and every answer stay on your device, the model runs in LM Studio on the same computer, and Arunika opens no connection to the internet.

It is meant for students and researchers who want answers they can trace back to the page, and for anyone holding documents that should not be uploaded to a third-party service, such as contracts, internal reports, or personal records.

## Status

Arunika is in active development. There is no release or installer yet, so for now it runs from source.

What works today:

- Onboarding: choose a data folder, connect LM Studio, pick a chat model and an embedding model, and add your first sources.
- Notebooks: create, rename, pin, search, and delete.
- Sources: PDF (text-based), DOCX, TXT, Markdown, EPUB, local HTML files, and pasted text, up to 300 per notebook. Each source is processed in the background and gets a short source guide with its main topics.
- Source viewer: the guide, the extracted text, and the passage a citation points to, highlighted.
- Chat: answers that cite numbered passages you can click, a collapsible view of the model's reasoning while it answers, Stop and Regenerate, suggested follow-up questions, and per-notebook settings for style, answer length, and output language (English or Indonesian).
- Notes: write your own notes in Markdown, save a chat answer together with its citations, and turn any note into a source.
- Studio reports: a briefing doc, a study guide, or a report you describe, written in the background from your selected sources with clickable citations. Reports can be copied or exported as Markdown.
- LM Studio control: Arunika can start the LM Studio server when it opens, keep your models loaded, and unload them when it closes. You can turn this off in Settings > General.
- English and Indonesian interface, light and dark themes.

Not built yet: the rest of Studio (flashcards, quizzes, mind maps), notebook export and import, and the Windows installer. Features planned for later versions appear in the interface as locked and marked "Under development".

## What you need

- Windows. macOS and Linux are not supported in this version.
- [LM Studio](https://lmstudio.ai) with its local server enabled. Arunika has been tested with LM Studio 0.4.15.
- A chat model and an embedding model downloaded in LM Studio. Arunika is tested with `google/gemma-4-e2b` for chat and `text-embedding-nomic-embed-text-v1.5` for embeddings.
- The target machine for v1 has 8 GB of RAM and a GPU.

## Running from source

Install these first:

- The [Tauri prerequisites for Windows](https://v2.tauri.app/start/prerequisites/) (Microsoft C++ Build Tools and WebView2).
- Rust 1.90 or newer.
- Node.js (development uses version 22).
- Python 3.13 and [uv](https://docs.astral.sh/uv/).

Then, from the repository root:

```
npm install
cd sidecar
uv sync
cd ..
npm run tauri dev
```

`uv sync` creates `sidecar/.venv`, which the app uses to start its Python sidecar in development. On first launch, Arunika asks where to store your data (by default `%APPDATA%\Arunika`) and helps you connect LM Studio.

## Running the tests

```
npx tsc --noEmit
npm test

cd src-tauri
cargo test

cd ../sidecar
uv run pytest -q
uv run ruff check .
```

Tests that need a running LM Studio are skipped by default.

## Project layout

- `src/`: the React interface.
- `src-tauri/`: the Rust core. It owns the database, the job queue, retrieval, and the connection to LM Studio.
- `sidecar/`: a Python process for document parsing, chunking, and calls to the model. It talks to the Rust core over stdin and stdout only and opens no network port.
- `eval/`: the evaluation set, with test questions and third-party documents used to measure answer quality. `eval/runEval.mjs` runs it against a debug build of the app; the comment at the top of the file shows how.

## Privacy

Arunika connects only to the LM Studio URL you configure, and that URL must point to this computer or your local network. It sends no telemetry, checks for no updates, and loads no fonts or assets from the internet. Your notebooks are stored in the data folder you choose during onboarding.

## Contributing

Issues and suggestions are welcome. Pull requests are not being accepted while v1 is in development.

## License

Copyright (C) 2026 SoloWPM23

Arunika is free software: you can redistribute it and/or modify it under the terms of the GNU Affero General Public License as published by the Free Software Foundation, version 3. See [LICENSE](LICENSE) for the full text.

Some files keep their own licenses. The documents in `eval/fixtures/` are third-party works, each under the license listed in [eval/fixtureSources.md](eval/fixtureSources.md); one of them is licensed for non-commercial use only. The bundled tokenizer in `sidecar/arunikaSidecar/resources/` is Apache-2.0, as noted in its README.
