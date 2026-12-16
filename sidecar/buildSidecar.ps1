# Mengemas sidecar Python menjadi folder arunikaSidecar (PyInstaller onedir) lalu menyalinnya ke src-tauri/binaries.
$ErrorActionPreference = "Stop"
Set-Location $PSScriptRoot
if (-not (Test-Path "arunikaSidecar/resources/reranker/model.onnx")) {
    throw "Model reranker belum ada. Jalankan sidecar/tools/buildReranker.py lebih dulu."
}
uv run pyinstaller --noconfirm --clean --onedir --name arunikaSidecar --paths . `
    --add-data "$PSScriptRoot/arunikaSidecar/resources;arunikaSidecar/resources" `
    --distpath dist --workpath build --specpath build "$PSScriptRoot/arunikaSidecar/__main__.py"
if ($LASTEXITCODE -ne 0) { throw "PyInstaller gagal." }
Remove-Item -Recurse -Force "dist/arunikaSidecar/_internal/pymupdf/layout", "dist/arunikaSidecar/_internal/pymupdf/mupdf-devel"
$target = Join-Path $PSScriptRoot "../src-tauri/binaries/arunikaSidecar"
if (Test-Path $target) { Remove-Item -Recurse -Force $target }
New-Item -ItemType Directory -Force (Split-Path $target) | Out-Null
Copy-Item -Recurse "dist/arunikaSidecar" $target
