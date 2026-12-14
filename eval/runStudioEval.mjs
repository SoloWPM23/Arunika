// Eval JSON valid per tipe Studio lewat aplikasi yang sedang berjalan, dengan laporan Markdown dan JSON.
import fs from "node:fs";
import path from "node:path";
import { connectMainWindow } from "./cdp.mjs";

// Folder akar repo.
const repoRoot = path.resolve(import.meta.dirname, "..");
// Batas waktu satu output sebelum dianggap macet.
const outputTimeoutMs = 300_000;
// Variasi pengaturan per tipe; dipakai berurutan sesuai nomor run.
const variants = {
  flashcards: [
    { count: "fewer", difficulty: "easy", language: "id" },
    { count: "standard", difficulty: "medium", language: "en" },
    { count: "more", difficulty: "hard", language: "id" },
    { count: "standard", difficulty: "hard", language: "en" },
    { count: "fewer", difficulty: "medium", language: "id" },
  ],
  quiz: [
    { count: "fewer", difficulty: "easy", language: "id" },
    { count: "standard", difficulty: "medium", language: "en" },
    { count: "more", difficulty: "hard", language: "id" },
    { count: "standard", difficulty: "hard", language: "en" },
    { count: "fewer", difficulty: "medium", language: "id" },
  ],
  mindMap: [
    { focus: "", language: "id" },
    { focus: "SMOTE", language: "en" },
    { focus: "stabilitas feature importance", language: "id" },
    { focus: "", language: "en" },
    { focus: "Random Forest", language: "id" },
  ],
};

// Argumen command line yang sudah diurai.
const options = parseArgs(process.argv.slice(2));

// Mengurai argumen command line.
function parseArgs(args) {
  const parsed = { types: Object.keys(variants), runs: 5, out: "docs/evalResults", port: 9222 };
  for (let index = 0; index < args.length; index += 1) {
    const arg = args[index];
    if (arg === "--data") parsed.data = args[++index];
    else if (arg === "--types") parsed.types = args[++index].split(",");
    else if (arg === "--runs") parsed.runs = Number(args[++index]);
    else if (arg === "--out") parsed.out = args[++index];
    else if (arg === "--port") parsed.port = Number(args[++index]);
    else throw new Error(`unknown argument ${arg}`);
  }
  if (!parsed.data) throw new Error("--data <folder data eval> is required");
  return parsed;
}

// Menunggu beberapa milidetik.
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

// Menghitung jumlah item isi output.
const itemCount = (content) =>
  content?.cards?.length ?? content?.questions?.length ?? content?.root?.children?.reduce((sum, topic) => sum + 1 + topic.children.length, 1) ?? 0;

// Membuat satu output, menunggu selesai, membaca percobaan dan job yang gagal dari app.log, lalu menghapusnya.
async function measure(call, notebookId, kind, variant) {
  const logPath = path.join(path.resolve(options.data), "logs", "app.log");
  const started = Date.now();
  const created = await call("generateStudio", { notebookId, kind, options: { customPrompt: "", focus: "", ...variant } });
  try {
    let summary = created;
    while (!["ready", "failed"].includes(summary.status)) {
      if (Date.now() - started > outputTimeoutMs) throw new Error(`${kind} ${created.id} did not finish in time`);
      await sleep(2000);
      summary = (await call("listStudioOutputs", { notebookId })).find((output) => output.id === created.id);
    }
    const lines = fs.readFileSync(logPath, "utf8").split("\n").filter((text) => text.includes(created.id));
    const valid = lines.find((text) => text.includes("valid on attempt"));
    const detail = summary.status === "ready" ? await call("getStudioOutput", { outputId: created.id }) : null;
    return {
      type: kind,
      variant,
      status: summary.status,
      errorKind: summary.errorKind,
      attempts: valid ? Number(valid.trim().split(" ").pop()) : null,
      failedJobs: lines.filter((text) => text.includes(`studio job ${created.id} failed`)).length,
      items: itemCount(detail?.contentJson),
      seconds: (Date.now() - started) / 1000,
    };
  } finally {
    await call("deleteStudioOutput", { outputId: created.id });
  }
}

// Valid di percobaan pertama: tidak ada job yang gagal dan sidecar berhasil di percobaan pertama.
const firstTry = (row) => row.status === "ready" && row.attempts === 1 && !row.failedJobs;

// Menghitung persentase, atau "-" jika pembagi nol.
const percent = (part, whole) => (whole === 0 ? "-" : `${((100 * part) / whole).toFixed(0)}%`);

// Menyusun laporan Markdown dari semua hasil hari itu.
function report(date, results) {
  const lines = [`# Eval JSON Studio ${date}`, "", "Setiap output dibuat lewat aplikasi dengan sumber notebook \"Eval chat\" lalu dihapus. Percobaan dibaca dari app.log: sidecar mencoba ulang maksimal 3 kali per job, dan job yang gagal diulang oleh worker.", ""];
  lines.push("| Tipe | Run | Valid di percobaan pertama | Valid setelah coba ulang | Gagal | Median detik |", "|---|---|---|---|---|---|");
  for (const type of Object.keys(variants)) {
    const rows = results.filter((row) => row.type === type);
    if (rows.length === 0) continue;
    const seconds = rows.map((row) => row.seconds).sort((a, b) => a - b);
    lines.push(
      `| ${type} | ${rows.length} | ${percent(rows.filter(firstTry).length, rows.length)} | ${percent(rows.filter((row) => row.status === "ready").length, rows.length)} | ${rows.filter((row) => row.status !== "ready").length} | ${seconds[Math.floor(seconds.length / 2)].toFixed(1)} |`,
    );
  }
  lines.push("", "## Per run", "", "| Tipe | Pengaturan | Status | Percobaan | Job gagal | Item | Detik |", "|---|---|---|---|---|---|---|");
  for (const row of results) {
    lines.push(`| ${row.type} | ${Object.values(row.variant).filter(Boolean).join(", ")} | ${row.status}${row.errorKind ? ` (${row.errorKind})` : ""} | ${row.attempts ?? "-"} | ${row.failedJobs ?? 0} | ${row.items} | ${row.seconds.toFixed(1)} |`);
  }
  return lines.join("\n") + "\n";
}

// Menjalankan eval untuk tipe yang dipilih lalu menambahkan hasilnya ke laporan hari itu.
async function main() {
  const session = await connectMainWindow(options.port);
  // Memanggil command Tauri lewat jendela Arunika.
  const call = (command, args = {}) =>
    session.evaluate(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)}, ${JSON.stringify(args)})`);
  const notebook = (await call("listNotebooks", { search: "", sort: "recent" })).find((item) => item.title === "Eval chat");
  if (!notebook) throw new Error('notebook "Eval chat" not found; run eval/runEval.mjs first to prepare it');
  const date = new Date().toLocaleDateString("sv-SE");
  const outDir = path.resolve(repoRoot, options.out);
  const jsonPath = path.join(outDir, `${date}-studio.json`);
  const results = fs.existsSync(jsonPath) ? JSON.parse(fs.readFileSync(jsonPath, "utf8")).results : [];
  for (const type of options.types) {
    for (let run = 0; run < options.runs; run += 1) {
      const row = await measure(call, notebook.id, type, variants[type][run % variants[type].length]);
      console.log(`${type} ${run + 1}: ${row.status}, percobaan ${row.attempts ?? "-"}, job gagal ${row.failedJobs}, ${row.items} item, ${row.seconds.toFixed(1)} s`);
      results.push(row);
      fs.mkdirSync(outDir, { recursive: true });
      fs.writeFileSync(jsonPath, JSON.stringify({ date, results }, null, 2));
      fs.writeFileSync(path.join(outDir, `${date}-studio.md`), report(date, results));
    }
  }
  console.log(`laporan: ${path.join(outDir, `${date}-studio.md`)}`);
  session.close();
}

await main();
