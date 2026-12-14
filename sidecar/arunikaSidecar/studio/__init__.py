# Method RPC studio.generate untuk output Studio.
from arunikaSidecar.rpcServer import rpcServer
from arunikaSidecar.runtimeAdapter import runtimeError
from arunikaSidecar.runtimeConfig import runtimeState
from arunikaSidecar.studio.mindMapGenerator import generateMindMap
from arunikaSidecar.studio.practiceGenerator import generatePractice
from arunikaSidecar.studio.reportGenerator import generateReport

# Generator per tipe output Studio.
generators = {
    "report": generateReport,
    "flashcards": generatePractice,
    "quiz": generatePractice,
    "mindMap": generateMindMap,
}


# Mendaftarkan method studio.generate.
def registerStudioHandlers(server: rpcServer, state: runtimeState) -> None:
    # Handler studio.generate yang memilih generator sesuai tipe.
    async def studioGenerate(params: dict, context) -> dict:
        from arunikaSidecar.ingestHandlers import requireParams

        requireParams(params, "type", "passages")
        generator = generators.get(params["type"])
        if generator is None:
            raise runtimeError("invalidRequest", f"unsupported Studio type {params['type']}")
        return await generator(state.requireAdapter(), params)

    server.register("studio.generate", studioGenerate)
