// Sesi Chrome DevTools Protocol ke jendela utama Arunika untuk runner eval.

// Mencari jendela utama Arunika lewat port debug WebView2.
export async function connectMainWindow(port) {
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
