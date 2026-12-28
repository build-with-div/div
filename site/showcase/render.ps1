# Rebuild the site's screenshots with Div (Windows).
#
#   powershell -File site\showcase\render.ps1 [scene...]
#
# Builds div-site-showcase in release mode with the CI Skia flags and the
# shared prebuilt Skia (docs/DEVELOPMENT.md), compiles its snippets and tests,
# then writes every scene, light and dark, and every docs example
# (`docs-<name>`, or `docs` for all of them) to site/src/assets/showcase/.
# Commit the PNGs it changes. The site's own build never runs this: it only
# reads the committed images.
$Scenes = $args
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot\..\..").Path
$main = (git -C $root worktree list --porcelain | Select-Object -First 1) -replace '^worktree ', ''

if (-not (Get-Command clang -ErrorAction SilentlyContinue) -and (Test-Path 'C:\Program Files\LLVM\bin')) {
    $env:Path = "C:\Program Files\LLVM\bin;$env:Path"
    $env:LIBCLANG_PATH = 'C:\Program Files\LLVM\bin'
}
# The windows-msvc job's SKIA_GN_ARGS in .github/workflows/ci.yml, so the
# shared prebuilt Skia archive is the one CI uses.
$env:SKIA_GN_ARGS = 'skia_pdf_subset_harfbuzz=true skia_use_system_harfbuzz=false extra_cflags += [ "-DSK_SUPPORT_LEGACY_CONIC_CHOP", "-DSK_ENABLE_LEGACY_SHADERCONTEXT", "-USK_ENABLE_AVX512_OPTS", "-DSK_AVOID_SLOW_RASTER_PIPELINE_BLURS", "-DSK_SUPPORT_LEGACY_ANISOTROPIC_MIPMAP_SCALE", "-DSK_SUPPORT_LEGACY_RRECT_TRANSFORM", "-DSK_LEGACY_INITWITHPREV_LAYER_SIZING", "-DSK_USE_FREETYPE_EMBOLDEN", "-DSK_GAMMA_EXPONENT=1.2", "-DSK_GAMMA_CONTRAST=0.2", "-USK_GAMMA_APPLY_TO_A8", "-fno-strict-aliasing", "-msse3", "/clang:-ffp-contract=off" ]'
$env:SKIA_NINJA_COMMAND = 'ninja'
$env:RUST_MIN_STACK = '4194304'
if (-not $env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = Join-Path $main 'out\cargo-site' }
python (Join-Path $root 'tools\skia_prebuilt.py') env | Out-String | Invoke-Expression

$manifest = Join-Path $PSScriptRoot 'Cargo.toml'
cargo build --release --locked --manifest-path $manifest
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
# Also compile the test snippets (src/snippets/testing.rs) without running them.
cargo test --release --locked --no-run --manifest-path $manifest
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
$out = Join-Path $root 'site\src\assets\showcase'
& (Join-Path $env:CARGO_TARGET_DIR 'release\div-site-showcase.exe') $out @Scenes
exit $LASTEXITCODE
