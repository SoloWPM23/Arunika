// Benchmark kinerja Arunika lewat aplikasi yang sedang berjalan: token pertama, ingest PDF 50 halaman, Report 7 sumber, dan tugas UI panjang.
import fs from "node:fs";
import path from "node:path";
import { connectMainWindow } from "./cdp.mjs";

// Folder akar repo.
const repoRoot = path.resolve(import.meta.dirname, "..");
// PDF 50 halaman untuk ingest dan source guide.
const longPdf = path.join(repoRoot, "eval", "benchmarkFixtures", "imbalancedDataReview.pdf");
// Tujuh sumber untuk Report: empat fixture eval dan tiga fixture benchmark.
const reportSources = [
  ...fs.readdirSync(path.join(repoRoot, "eval", "fixtures")).map((name) => path.join(repoRoot, "eval", "fixtures", name)),
  ...fs.readdirSync(path.join(repoRoot, "eval", "benchmarkFixtures")).map((name) => path.join(repoRoot, "eval", "benchmarkFixtures", name)),
];
// Batas waktu satu ingest atau satu Report sebelum dianggap macet.
const timeoutMs = 600_000;

// Argumen command line yang sudah diurai.
const options = parseArgs(process.argv.slice(2));

// Mengurai argumen command line.
function parseArgs(args) {
  const parsed = { tests: ["ttft", "ingest", "report"], runs: 5, ingestRuns: 3, out: "docs/evalResults", port: 9222 };
  for (let index = 0; index < args.length; index += 1) {
    const arg = args[index];
    if (arg === "--tests") parsed.tests = args[++index].split(",");
    else if (arg === "--runs") parsed.runs = Number(args[++index]);
    else if (arg === "--ingestRuns") parsed.ingestRuns = Number(args[++index]);
    else if (arg === "--out") parsed.out = args[++index];
    else if (arg === "--port") parsed.port = Number(args[++index]);
    else throw new Error(`unknown argument ${arg}`);
  }
  return parsed;
}

// Menunggu beberapa milidetik.
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

// Sesi CDP ke jendela utama.
let session;
// Memanggil command Tauri lewat jendela Arunika.
const call = (command, args = {}) =>
  session.evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)}, ${JSON.stringify(args)})`);

// Bertanya lewat askQuestion dan mencatat waktu token pertama, token jawaban pertama, dan total di webview.
const askTimed = (notebookId, question) =>
  session.evaluate(`(async () => {
    const internals = window.__TAURI_INTERNALS__;
    const started = performance.now();
    const times = {};
    const id = internals.transformCallback((raw) => {
      const event = raw?.message ?? raw;
      if (event?.kind !== "token") return;
      times.firstTokenMs ??= performance.now() - started;
      if (event.channel !== "reasoning") times.firstAnswerMs ??= performance.now() - started;
    });
    try {
      const message = await internals.invoke("askQuestion", { ...${JSON.stringify({ notebookId, question })}, onEvent: "__CHANNEL__:" + id });
      return { ...times, totalMs: performance.now() - started, status: message.status };
    } finally {
      internals.unregisterCallback?.(id);
    }
  })()`);

// Mulai mencatat tugas UI yang memblokir lebih dari 50 ms.
const watchLongTasks = () =>
  session.evaluate(`(() => {
    window.__longTasks = [];
    window.__longTaskObserver?.disconnect();
    window.__longTaskObserver = new PerformanceObserver((list) => window.__longTasks.push(...list.getEntries().map((entry) => entry.duration)));
    window.__longTaskObserver.observe({ type: "longtask" });
    return true;
  })()`);

// Mengambil durasi tugas UI terpanjang sejak watchLongTasks.
const longestTask = () => session.evaluate("Math.max(0, ...(window.__longTasks ?? []))");

// Memuat ulang UI lalu membuka notebook di layar agar progresnya dirender selama pengukuran.
async function openInUi(title) {
  await session.evaluate("setTimeout(() => location.reload(), 0), true");
  for (let attempt = 0; attempt < 60; attempt += 1) {
    await sleep(500);
    const opened = await session
      .evaluate(`(() => {
        const card = [...document.querySelectorAll("article button")].find((button) => button.getAttribute("aria-label") === ${JSON.stringify(title)});
        card?.click();
        return !!card;
      })()`)
      .catch(() => false);
    if (opened) return sleep(1500);
  }
  throw new Error(`notebook ${title} did not appear on Home`);
}

// Mencari notebook berdasarkan judul, atau membuatnya.
async function notebookTitled(title) {
  const found = (await call("listNotebooks", { search: "", sort: "recent" })).find((item) => item.title === title);
  return found ?? (await call("createNotebook", { title }));
}

// Menunggu semua sumber notebook ready dan mencatat kapan setiap sumber siap dicari dan selesai.
async function waitSources(notebookId, started) {
  const searchable = {};
  while (Date.now() - started < timeoutMs) {
    const sources = await call("listSources", { notebookId });
    for (const source of sources) {
      if (source.status === "failed") throw new Error(`${source.title} failed: ${source.errorKind}`);
      if (["summarizing", "ready"].includes(source.status)) searchable[source.id] ??= Date.now() - started;
    }
    if (sources.length && sources.every((source) => source.status === "ready")) return { searchable, readyMs: Date.now() - started };
    await sleep(250);
  }
  throw new Error("sources did not finish in time");
}

// Mengukur waktu token pertama dan token jawaban pertama di notebook eval chat.
async function ttft() {
  const notebook = (await call("listNotebooks", { search: "", sort: "recent" })).find((item) => item.title === "Eval chat");
  if (!notebook) throw new Error('notebook "Eval chat" not found; run eval/runEval.mjs first to prepare it');
  const questions = JSON.parse(fs.readFileSync(path.join(repoRoot, "eval", "evalQuestions.json"), "utf8")).questions.filter((item) => item.type === "factual");
  const rows = [];
  for (let run = 0; run < options.runs; run += 1) {
    await call("clearChat", { notebookId: notebook.id });
    const row = await askTimed(notebook.id, questions[run % questions.length].question);
    console.log(`ttft ${run + 1}: token pertama ${row.firstTokenMs?.toFixed(0)} ms, jawaban pertama ${row.firstAnswerMs?.toFixed(0)} ms, total ${row.totalMs.toFixed(0)} ms`);
    rows.push(row);
  }
  return rows;
}

// Mengukur ingest PDF 50 halaman di notebook baru beserta tugas UI terpanjang, lalu menghapus notebook itu.
async function ingest() {
  const rows = [];
  for (let run = 0; run < options.ingestRuns; run += 1) {
    const notebook = await call("createNotebook", { title: `Benchmark ingest ${run + 1}` });
    try {
      await openInUi(notebook.title);
      await watchLongTasks();
      const started = Date.now();
      await call("addSourceFiles", { notebookId: notebook.id, paths: [longPdf] });
      const { searchable, readyMs } = await waitSources(notebook.id, started);
      const row = { searchableMs: Object.values(searchable)[0], readyMs, longestTaskMs: await longestTask() };
      console.log(`ingest ${run + 1}: siap dicari ${row.searchableMs} ms, guide selesai ${row.readyMs} ms, tugas UI terpanjang ${row.longestTaskMs} ms`);
      rows.push(row);
    } finally {
      await call("deleteNotebook", { id: notebook.id });
    }
  }
  return rows;
}

// Mengukur pembuatan Report dari 7 sumber beserta tugas UI terpanjang; notebook disiapkan sekali dan dipakai ulang.
async function report() {
  const notebook = await notebookTitled("Benchmark report");
  if ((await call("listSources", { notebookId: notebook.id })).length < reportSources.length) {
    await call("addSourceFiles", { notebookId: notebook.id, paths: reportSources });
  }
  await waitSources(notebook.id, Date.now());
  await openInUi(notebook.title);
  const rows = [];
  for (let run = 0; run < options.runs; run += 1) {
    await watchLongTasks();
    const started = Date.now();
    const created = await call("generateStudio", { notebookId: notebook.id, kind: "report", options: await call("getStudioOptions", { notebookId: notebook.id, kind: "report" }) });
    try {
      let summary = created;
      while (!["ready", "failed"].includes(summary.status)) {
        if (Date.now() - started > timeoutMs) throw new Error("report did not finish in time");
        await sleep(500);
        summary = (await call("listStudioOutputs", { notebookId: notebook.id })).find((output) => output.id === created.id);
      }
      const row = { status: summary.status, ms: Date.now() - started, longestTaskMs: await longestTask() };
      console.log(`report ${run + 1}: ${row.status} dalam ${row.ms} ms, tugas UI terpanjang ${row.longestTaskMs} ms`);
      rows.push(row);
    } finally {
      await call("deleteStudioOutput", { outputId: created.id });
    }
  }
  return rows;
}

// Median, minimum, dan maksimum sebuah daftar angka.
const stats = (values) => {
  const sorted = values.filter((value) => typeof value === "number").sort((a, b) => a - b);
  return sorted.length ? { median: sorted[Math.floor(sorted.length / 2)], min: sorted[0], max: sorted.at(-1) } : null;
};

// Menulis angka detik dengan satu desimal.
const seconds = (ms) => (ms / 1000).toFixed(1);

// Satu baris tabel laporan; hasil dinilai dari median dan menyebut run yang melewati target.
const line = (name, values, targetMs) => {
  const result = stats(values);
  if (!result) return `| ${name} | - | - | - | ${targetMs ? `<= ${seconds(targetMs)} s` : "-"} | - |`;
  const runs = values.filter((value) => typeof value === "number");
  const over = runs.filter((value) => value > targetMs).length;
  const overText = over ? `, ${over} dari ${runs.length} run di atas target` : "";
  const verdict = targetMs ? `${result.median <= targetMs ? "lulus" : "gagal"}${overText}` : "diukur";
  return `| ${name} | ${seconds(result.median)} s | ${seconds(result.min)} s | ${seconds(result.max)} s | ${targetMs ? `<= ${seconds(targetMs)} s` : "-"} | ${verdict} |`;
};

// Menyusun laporan Markdown dari hasil benchmark hari itu.
function markdown(date, results) {
  const lines = [`# Benchmark kinerja ${date}`, "", "Diukur lewat aplikasi Arunika yang sedang berjalan dengan model uji SRS bagian 1.3, di mesin uji. Waktu token diukur di webview dari pengiriman pertanyaan sampai event token pertama.", ""];
  lines.push("| Ukuran | Median | Min | Maks | Target | Hasil |", "|---|---|---|---|---|---|");
  const { ttft: chat = [], ingest: pdf = [], report: studio = [] } = results;
  lines.push(line("Token pertama (NFR-PERF-01)", chat.map((row) => row.firstTokenMs), 3000));
  lines.push(line("Token jawaban pertama (NFR-PERF-01a)", chat.map((row) => row.firstAnswerMs), 15_000));
  lines.push(line("Jawaban selesai", chat.map((row) => row.totalMs)));
  lines.push(line("PDF 50 halaman siap dicari (NFR-PERF-02)", pdf.map((row) => row.searchableMs), 60_000));
  lines.push(line("Source guide PDF 50 halaman selesai (NFR-PERF-03)", pdf.map((row) => row.readyMs), 120_000));
  lines.push(line("Report 7 sumber (NFR-PERF-04)", studio.map((row) => row.ms), 90_000));
  const longest = Math.max(0, ...[...pdf, ...studio].map((row) => row.longestTaskMs));
  lines.push("", `Tugas UI terpanjang selama ingest dan Report (NFR-PERF-08, batas 100 ms): ${longest.toFixed(0)} ms, ${longest <= 100 ? "lulus" : "gagal"}.`);
  lines.push("", "## Per run", "", "```json", JSON.stringify(results, null, 2), "```");
  return lines.join("\n") + "\n";
}

// Menjalankan benchmark yang dipilih lalu menulis laporan JSON dan Markdown hari itu.
async function main() {
  session = await connectMainWindow(options.port);
  const date = new Date().toLocaleDateString("sv-SE");
  const outDir = path.resolve(repoRoot, options.out);
  const jsonPath = path.join(outDir, `${date}-benchmark.json`);
  const results = fs.existsSync(jsonPath) ? JSON.parse(fs.readFileSync(jsonPath, "utf8")).results : {};
  const tests = { ttft, ingest, report };
  for (const name of options.tests) {
    results[name] = await tests[name]();
    fs.mkdirSync(outDir, { recursive: true });
    fs.writeFileSync(jsonPath, JSON.stringify({ date, results }, null, 2));
    fs.writeFileSync(path.join(outDir, `${date}-benchmark.md`), markdown(date, results));
  }
  console.log(`laporan: ${path.join(outDir, `${date}-benchmark.md`)}`);
  session.close();
}

await main();
