// Eval chat Arunika lewat aplikasi yang sedang berjalan, dengan laporan Markdown dan JSON.
import fs from "node:fs";
import path from "node:path";
import { DatabaseSync } from "node:sqlite";

// Folder akar repo.
const repoRoot = path.resolve(import.meta.dirname, "..");
// Argumen command line yang sudah diurai.
const options = parseArgs(process.argv.slice(2));
const chatModel = "google/gemma-4-e2b";
const embeddingModel = "text-embedding-nomic-embed-text-v1.5";
const baseUrl = options.url ?? "http://127.0.0.1:505";
const notebookTitle = "Eval chat";
// Batas waktu satu jawaban sebelum dibatalkan.
const answerTimeoutMs = 240_000;
// Soal yang dipakai untuk uji gaya Custom.
const customQuestionIds = ["q01", "q05", "q09", "q13", "q28"];
// Peran yang dipakai untuk uji gaya Custom.
const customRoles = [
  "Act as a thesis supervisor who questions every claim and asks which evidence supports it.",
  "Explain like a friendly high school teacher, using simple words and one everyday analogy.",
];

// Mengurai argumen command line.
function parseArgs(args) {
  const parsed = { runs: 3, custom: true, out: "docs/evalResults" };
  for (let index = 0; index < args.length; index += 1) {
    const arg = args[index];
    if (arg === "--data") parsed.data = args[++index];
    else if (arg === "--runs") parsed.runs = Number(args[++index]);
    else if (arg === "--only") parsed.only = args[++index].split(",");
    else if (arg === "--no-custom") parsed.custom = false;
    else if (arg === "--out") parsed.out = args[++index];
    else if (arg === "--url") parsed.url = args[++index];
    else if (arg === "--port") parsed.port = Number(args[++index]);
    else throw new Error(`unknown argument ${arg}`);
  }
  if (!parsed.data) throw new Error("--data <folder data eval> is required");
  return parsed;
}

// Mencari jendela utama Arunika lewat port debug WebView2.
async function connectMainWindow(port) {
  const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
  for (const target of targets.filter((item) => item.type === "page")) {
    const session = await cdpSession(target.webSocketDebuggerUrl);
    const label = await session.evaluate("window.__TAURI_INTERNALS__?.metadata?.currentWindow?.label ?? null");
    if (label === "main") return session;
    session.close();
  }
  throw new Error("main window not found; is Arunika running with the debug port?");
}

// Membuka sesi CDP yang menolak request tertunda jika koneksi tertutup.
function cdpSession(url) {
  const socket = new WebSocket(url);
  const pending = new Map();
  let nextId = 1;
  let closed = null;
  socket.onmessage = (event) => {
    const reply = JSON.parse(event.data);
    pending.get(reply.id)?.resolve(reply);
    pending.delete(reply.id);
  };
  socket.onclose = () => {
    closed = new Error("the connection to Arunika closed; was the app closed during the eval?");
    for (const { reject } of pending.values()) reject(closed);
    pending.clear();
  };
  // Mengirim perintah CDP dan menunggu balasannya.
  const send = (method, params) =>
    new Promise((resolve, reject) => {
      if (closed) return reject(closed);
      const id = nextId++;
      pending.set(id, { resolve, reject });
      socket.send(JSON.stringify({ id, method, params }));
    });
  // Mengevaluasi ekspresi JavaScript di jendela Arunika.
  const evaluate = async (expression) => {
    const reply = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (reply.error) throw new Error(reply.error.message);
    if (reply.result.exceptionDetails) {
      throw new Error(reply.result.exceptionDetails.exception?.value ?? reply.result.exceptionDetails.text);
    }
    return reply.result.result.value;
  };
  return new Promise((resolve, reject) => {
    socket.onopen = () => resolve({ evaluate, close: () => socket.close() });
    socket.onerror = () => reject(new Error(`cannot open ${url}`));
  });
}

// Sesi CDP ke jendela utama.
let session;
// Memanggil command Tauri lewat jendela Arunika.
const call = (command, args = {}) =>
  session.evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)}, ${JSON.stringify(args)})`);

// Mengirim pertanyaan lewat askQuestion dengan channel kosong dan mengembalikan pesan akhirnya.
const ask = (notebookId, question) =>
  session.evaluate(`(async () => {
    const internals = window.__TAURI_INTERNALS__;
    const id = internals.transformCallback(() => {});
    try {
      const args = ${JSON.stringify({ notebookId, question })};
      return await internals.invoke("askQuestion", { ...args, onEvent: "__CHANNEL__:" + id });
    } finally {
      internals.unregisterCallback?.(id);
    }
  })()`);

// Menunggu beberapa milidetik.
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

// Menyiapkan folder data, pengaturan runtime, dan notebook eval sampai semua fixture ready.
async function prepareNotebook() {
  const status = await call("getAppStatus");
  if (!status.configured) await call("configureDataDir", { dataDir: path.resolve(options.data) });
  await call("saveRuntimeSettings", {
    settings: { baseUrl, chatModel, embeddingModel, contextWindow: 8192 },
    completeOnboarding: true,
  });
  const notebooks = await call("listNotebooks", { search: "", sort: "recent" });
  const notebook = notebooks.find((item) => item.title === notebookTitle) ?? (await call("createNotebook", { title: notebookTitle }));
  const fixtures = path.join(repoRoot, "eval", "fixtures");
  if ((await call("listSources", { notebookId: notebook.id })).length === 0) {
    const paths = fs.readdirSync(fixtures).map((name) => path.join(fixtures, name));
    await call("addSourceFiles", { notebookId: notebook.id, paths });
  }
  for (;;) {
    const sources = await call("listSources", { notebookId: notebook.id });
    const waiting = sources.filter((source) => !["ready", "failed"].includes(source.status));
    if (waiting.length === 0) {
      const failed = sources.filter((source) => source.status === "failed");
      if (failed.length) throw new Error(`fixture failed: ${failed.map((source) => source.title).join(", ")}`);
      return notebook;
    }
    console.log(`menunggu ingest: ${waiting.map((source) => `${source.title} (${source.status})`).join(", ")}`);
    await sleep(10_000);
  }
}

// Menjawab satu soal dengan konfigurasi tertentu dan mencatat waktunya.
async function answer(notebookId, question, config) {
  await call("saveChatConfig", { notebookId, config });
  await call("clearChat", { notebookId });
  const started = Date.now();
  const timeout = setTimeout(() => void call("cancelAnswer", { notebookId }), answerTimeoutMs);
  try {
    const message = await ask(notebookId, question);
    return { ...message, wallMs: Date.now() - started };
  } finally {
    clearTimeout(timeout);
  }
}

// Entitas HTML yang diterjemahkan saat normalisasi.
const entities = { amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", nbsp: " " };

// Menyeragamkan teks untuk perbandingan: entitas, Unicode, tanda kutip, tanda hubung, spasi, dan huruf.
function normalize(text) {
  return text
    .replace(/&(#x?[0-9a-f]+|[a-z]+);/gi, (match, code) => {
      if (code[0] !== "#") return entities[code.toLowerCase()] ?? match;
      return String.fromCodePoint(code[1].toLowerCase() === "x" ? parseInt(code.slice(2), 16) : Number(code.slice(1)));
    })
    .normalize("NFKC")
    .replace(/[‘’‚‛]/g, "'")
    .replace(/[“”„‟]/g, '"')
    .replace(/(\w)-\s*\n\s*(\w)/g, "$1$2")
    .replace(/\s+/g, " ")
    .trim()
    .toLowerCase();
}

// Menyeragamkan teks fakta kunci dengan koma desimal dianggap titik.
const normalizeFact = (text) => normalize(text).replace(/(\d),(\d)/g, "$1.$2");

// Menilai satu jawaban: sitasi benar, passage acuan, fakta kunci, dan penolakan.
function score(question, message) {
  const quotes = question.references.map((reference) => normalize(reference.quote));
  const cited = message.citations.map((citation) => ({
    number: citation.number,
    source: citation.sourceTitle,
    correct: quotes.some((quote) => normalize(citation.excerpt).includes(quote)),
  }));
  const content = normalizeFact(message.content);
  return {
    status: message.status,
    citations: cited.length,
    correctCitations: cited.filter((item) => item.correct).length,
    referencesFound: quotes.filter((quote) => message.citations.some((citation) => normalize(citation.excerpt).includes(quote))).length,
    keyFacts: question.keyFacts.length === 0 || question.keyFacts.every((fact) => content.includes(normalizeFact(fact))),
    refusedCorrectly: question.type === "outOfScope" ? message.status === "notFound" || cited.length === 0 : null,
  };
}

// Membuat embedding lewat LM Studio per 32 teks.
async function embed(texts, prefix) {
  const vectors = [];
  for (let start = 0; start < texts.length; start += 32) {
    const response = await fetch(`${baseUrl}/v1/embeddings`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ model: embeddingModel, input: texts.slice(start, start + 32).map((text) => prefix + text) }),
    });
    if (!response.ok) throw new Error(`embeddings ${response.status}: ${await response.text()}`);
    vectors.push(...(await response.json()).data.map((item) => item.embedding));
  }
  return vectors;
}

// Menghitung kemiripan cosine dua vektor.
const cosine = (a, b) => {
  let dot = 0;
  let normA = 0;
  let normB = 0;
  for (let index = 0; index < a.length; index += 1) {
    dot += a[index] * b[index];
    normA += a[index] * a[index];
    normB += b[index] * b[index];
  }
  return dot / Math.sqrt(normA * normB);
};

// Mengukur cosine passage terbaik per soal dengan prefiks yang sama dengan aplikasi.
async function measureThreshold(notebookId, questions) {
  const rules = JSON.parse(fs.readFileSync(path.join(repoRoot, "src-tauri", "resources", "embeddingPrefixes.json"), "utf8"));
  const prefixes = rules.rules.find((rule) => embeddingModel.includes(rule.match)) ?? { document: "", query: "" };
  const database = new DatabaseSync(path.join(path.resolve(options.data), "arunika.db"), { readOnly: true });
  const chunks = database.prepare("SELECT text FROM chunks WHERE notebookId = ?").all(notebookId).map((row) => row.text);
  database.close();
  const chunkVectors = await embed(chunks, prefixes.document);
  const questionVectors = await embed(questions.map((question) => question.question), prefixes.query);
  return questions.map((question, index) => ({
    id: question.id,
    type: question.type,
    best: Math.max(...chunkVectors.map((vector) => cosine(questionVectors[index], vector))),
  }));
}

// Menghitung persentase, atau "-" jika pembagi nol.
const percent = (part, whole) => (whole === 0 ? "-" : `${((100 * part) / whole).toFixed(1)}%`);

// Merangkum metrik satu putaran.
function summarize(rows) {
  const inScope = rows.filter((row) => row.type !== "outOfScope");
  const answered = inScope.filter((row) => row.score.status === "complete");
  const citations = answered.reduce((sum, row) => sum + row.score.citations, 0);
  const correct = answered.reduce((sum, row) => sum + row.score.correctCitations, 0);
  const references = inScope.reduce((sum, row) => sum + row.referenceCount, 0);
  const found = inScope.reduce((sum, row) => sum + row.score.referencesFound, 0);
  const outScope = rows.filter((row) => row.type === "outOfScope");
  return {
    citationPrecision: percent(correct, citations),
    referenceRecall: percent(found, references),
    keyFacts: percent(inScope.filter((row) => row.score.keyFacts).length, inScope.length),
    falseRefusals: `${inScope.filter((row) => row.score.status === "notFound").length} dari ${inScope.length}`,
    outOfScopeRefusals: percent(outScope.filter((row) => row.score.refusedCorrectly).length, outScope.length),
    failed: rows.filter((row) => !["complete", "notFound"].includes(row.score.status)).length,
    medianSeconds: median(rows.map((row) => row.wallMs / 1000)).toFixed(1),
  };
}

// Mengambil median.
const median = (values) => {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted.length ? sorted[Math.floor(sorted.length / 2)] : 0;
};

// Menyusun laporan Markdown eval.
function report({ date, runs, custom, threshold }) {
  const lines = [`# Eval chat ${date}`, ""];
  lines.push(`Model chat \`${chatModel}\` (context 8192), embedding \`${embeddingModel}\`, LM Studio di ${baseUrl}.`);
  lines.push("Style Default, length Default, bahasa output mengikuti bahasa soal. Setiap soal dijawab tanpa riwayat chat.", "");
  lines.push("## Ringkasan per putaran", "");
  lines.push("| Putaran | Citation precision | Passage acuan ditemukan | Fakta kunci | Penolakan salah | Penolakan out-of-scope | Gagal | Median detik |");
  lines.push("|---|---|---|---|---|---|---|---|");
  runs.forEach((rows, index) => {
    const s = summarize(rows);
    lines.push(`| ${index + 1} | ${s.citationPrecision} | ${s.referenceRecall} | ${s.keyFacts} | ${s.falseRefusals} | ${s.outOfScopeRefusals} | ${s.failed} | ${s.medianSeconds} |`);
  });
  lines.push("", "## Konsistensi antar putaran", "");
  const unstable = runs[0].filter((row) =>
    runs.some((rows) => {
      const other = rows.find((item) => item.id === row.id);
      return other.score.status !== row.score.status || other.score.keyFacts !== row.score.keyFacts;
    }),
  );
  lines.push(unstable.length === 0 ? "Status dan fakta kunci sama di semua putaran." : `Soal yang hasilnya berubah: ${unstable.map((row) => row.id).join(", ")}.`);
  lines.push("", "## Per soal", "");
  lines.push("| Soal | Tipe | Bahasa | " + runs.map((_, index) => `Putaran ${index + 1}`).join(" | ") + " |");
  lines.push("|---|---|---|" + runs.map(() => "---").join("|") + "|");
  for (const row of runs[0]) {
    const cells = runs.map((rows) => {
      const item = rows.find((other) => other.id === row.id).score;
      return `${item.status}, sitasi ${item.correctCitations}/${item.citations}, fakta ${item.keyFacts ? "ya" : "tidak"}`;
    });
    lines.push(`| ${row.id} | ${row.type} | ${row.language} | ${cells.join(" | ")} |`);
  }
  if (threshold) {
    const inScope = threshold.filter((row) => row.type !== "outOfScope").map((row) => row.best);
    const outScope = threshold.filter((row) => row.type === "outOfScope").map((row) => row.best);
    lines.push("", "## Ambang relevansi", "");
    lines.push(`Cosine passage terbaik: in-scope terendah ${Math.min(...inScope).toFixed(3)}, out-of-scope tertinggi ${Math.max(...outScope).toFixed(3)}. Ambang saat ini 0,70.`, "");
    lines.push("| Soal | Tipe | Cosine terbaik |", "|---|---|---|");
    for (const row of [...threshold].sort((a, b) => a.best - b.best)) lines.push(`| ${row.id} | ${row.type} | ${row.best.toFixed(3)} |`);
  }
  if (custom.length) {
    lines.push("", "## Gaya Custom (dinilai manual)", "");
    for (const row of custom) {
      lines.push(`### ${row.id}, peran ${customRoles.indexOf(row.role) + 1}`, "", `Peran: ${row.role}`, "", `Soal: ${row.question}`, "");
      lines.push(`Status ${row.status}. Jawaban:`, "", ...row.content.split("\n").map((line) => `> ${line}`), "");
    }
  }
  return lines.join("\n") + "\n";
}

// Menjalankan eval: menyiapkan notebook, menjawab semua soal per putaran, lalu menulis laporan.
async function main() {
  const evalSet = JSON.parse(fs.readFileSync(path.join(repoRoot, "eval", "evalQuestions.json"), "utf8"));
  const questions = evalSet.questions.filter((question) => !options.only || options.only.includes(question.id));
  session = await connectMainWindow(options.port ?? 9222);
  const notebook = await prepareNotebook();
  console.log(`notebook ${notebook.id} siap`);
  const baseConfig = { style: "default", customPrompt: null, responseLength: "default" };
  const runs = [];
  for (let run = 1; run <= options.runs; run += 1) {
    const rows = [];
    for (const question of questions) {
      const message = await answer(notebook.id, question.question, { ...baseConfig, outputLanguage: question.language });
      const row = { id: question.id, type: question.type, language: question.language, referenceCount: question.references.length, wallMs: message.wallMs, content: message.content, citations: message.citations, score: score(question, message) };
      console.log(`putaran ${run} ${question.id}: ${row.score.status}, sitasi ${row.score.correctCitations}/${row.score.citations}, ${(row.wallMs / 1000).toFixed(1)} s`);
      rows.push(row);
    }
    runs.push(rows);
  }
  const custom = [];
  if (options.custom) {
    for (const role of customRoles) {
      for (const question of questions.filter((item) => customQuestionIds.includes(item.id))) {
        const message = await answer(notebook.id, question.question, { style: "custom", customPrompt: role, responseLength: "default", outputLanguage: question.language });
        console.log(`custom ${question.id}: ${message.status}`);
        custom.push({ id: question.id, role, question: question.question, status: message.status, content: message.content });
      }
    }
  }
  await call("clearChat", { notebookId: notebook.id });
  const threshold = await measureThreshold(notebook.id, questions);
  const date = new Date().toLocaleDateString("sv-SE");
  const outDir = path.resolve(repoRoot, options.out);
  fs.mkdirSync(outDir, { recursive: true });
  fs.writeFileSync(path.join(outDir, `${date}-chat.md`), report({ date, runs, custom, threshold }));
  fs.writeFileSync(path.join(outDir, `${date}-chat.json`), JSON.stringify({ date, chatModel, embeddingModel, runs, custom, threshold }, null, 2));
  console.log(`laporan: ${path.join(outDir, `${date}-chat.md`)}`);
  session.close();
}

await main();
