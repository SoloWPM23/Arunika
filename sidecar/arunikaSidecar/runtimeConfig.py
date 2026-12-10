# Method config.update dan state runtime aktif sidecar.
from arunikaSidecar.lmStudioAdapter import lmStudioAdapter
from arunikaSidecar.rpcServer import rpcError, rpcServer


# Adapter runtime aktif dan context window yang dikirim Rust.
class runtimeState:
    # Membuat state tanpa adapter.
    def __init__(self):
        self.adapter: lmStudioAdapter | None = None
        self.contextWindow = 8192

    # Mengembalikan adapter aktif atau error jika runtime belum dikonfigurasi.
    def requireAdapter(self) -> lmStudioAdapter:
        if self.adapter is None:
            raise rpcError(-32002, "runtime is not configured", "runtimeUnavailable")
        return self.adapter


# Mendaftarkan method config.update.
def registerRuntimeHandlers(server: rpcServer, state: runtimeState) -> None:
    # Mengganti adapter dengan konfigurasi baru lalu menutup adapter lama.
    async def configUpdate(params: dict, context) -> str:
        missing = [key for key in ("baseUrl", "chatModel", "embeddingModel") if not params.get(key)]
        if missing:
            raise rpcError(-32602, f"missing parameters: {', '.join(missing)}")
        previous = state.adapter
        state.adapter = lmStudioAdapter(
            params["baseUrl"],
            params["chatModel"],
            params["embeddingModel"],
            params.get("embeddingPrefixes") or {},
        )
        state.contextWindow = int(params.get("contextWindow") or state.contextWindow)
        if previous is not None:
            await previous.close()
        return "ok"

    server.register("config.update", configUpdate)
