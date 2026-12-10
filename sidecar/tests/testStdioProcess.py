# Tes proses sidecar nyata lewat pipe stdio.
import subprocess
import sys
from pathlib import Path

from arunikaSidecar.rpcServer import encodeMessage
from rpcTestUtils import byId, collectMessages

# Folder akar sidecar.
sidecarRoot = Path(__file__).resolve().parent.parent
# Path harness sidecar untuk tes.
harnessPath = sidecarRoot / "tests" / "sidecarTestHarness.py"


# Menjalankan harness dengan pesan tertentu dan mengembalikan respons serta stderr.
def runHarness(messages: list[dict]) -> tuple[dict, str]:
    payload = b"".join(encodeMessage(message) for message in messages)
    completed = subprocess.run(
        [sys.executable, str(harnessPath)],
        input=payload,
        capture_output=True,
        timeout=60,
        cwd=sidecarRoot,
    )
    return byId(collectMessages(completed.stdout)), completed.stderr.decode("utf-8", "replace")


# Print liar masuk ke stderr.
def testStrayPrintGoesToStderr():
    responses, stderr = runHarness(
        [
            {"jsonrpc": "2.0", "id": 1, "method": "test.noisy"},
            {"jsonrpc": "2.0", "id": 2, "method": "shutdown"},
        ]
    )
    assert responses[1]["result"] == "ok"
    assert responses[2]["result"] == "ok"
    assert "stray output from a library" in stderr


# Unicode utuh bolak-balik lewat pipe.
def testUnicodeRoundTripOverPipes():
    text = "Kuantisasi é∑ " * 50_000
    responses, _ = runHarness(
        [
            {"jsonrpc": "2.0", "id": 1, "method": "test.echo", "params": {"text": text}},
            {"jsonrpc": "2.0", "id": 2, "method": "shutdown"},
        ]
    )
    assert responses[1]["result"]["text"] == text


# shutdown keluar bersih walau stdin masih terbuka.
def testShutdownExitsCleanlyWhileStdinIsStillOpen():
    process = subprocess.Popen(
        [sys.executable, "-m", "arunikaSidecar"],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        cwd=sidecarRoot,
    )
    process.stdin.write(encodeMessage({"jsonrpc": "2.0", "id": 1, "method": "shutdown"}))
    process.stdin.flush()
    try:
        exitCode = process.wait(timeout=30)
    finally:
        process.kill()
    stderr = process.stderr.read().decode("utf-8", "replace")
    assert byId(collectMessages(process.stdout.read()))[1]["result"] == "ok"
    assert exitCode == 0, stderr
    assert "Fatal Python error" not in stderr
