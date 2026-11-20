"""Method `config.update`: Rust mengirim konfigurasi runtime aktif (Architecture.md 5.2 dan 5.5)."""

from arunikaSidecar.lmStudioAdapter import lmStudioAdapter
from arunikaSidecar.rpcServer import rpcError, rpcServer


class runtimeState:
    """Adapter aktif dipakai method chat, embed, dan studio di milestone berikutnya."""

    def __init__(self):
        self.adapter: lmStudioAdapter | None = None
        self.contextWindow = 8192

    def requireAdapter(self) -> lmStudioAdapter:
        if self.adapter is None:
            raise rpcError(-32002, "runtime is not configured", "runtimeUnavailable")
        return self.adapter


def registerRuntimeHandlers(server: rpcServer, state: runtimeState) -> None:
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
