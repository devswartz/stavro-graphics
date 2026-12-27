# Windows workflow for Stavro Graphics M0 (PowerShell 5.1 or 7+).
#   ./scripts/windows.ps1 check    fmt check, clippy -D warnings, locked build, tests
#   ./scripts/windows.ps1 export   write dist/windows/Stavro-Graphics-M0-windows.pdf and validate it
#   ./scripts/windows.ps1 package  release build, .zip ($env:STAVRO_ARCHIVE), run the extracted
#                                  exe from an unrelated cwd, export + validate the PDF ($env:STAVRO_PDF)
#   ./scripts/windows.ps1 m11      M11 native shell: --shell-smoke, the UI Automation check
#                                  (scripts/windows-uia.ps1), --integration-check and
#                                  --regression-check, all into $env:STAVRO_M11 (dist/windows/m11)
# Prerequisites: Rust (rustup, MSVC toolchain), Visual Studio Build Tools (C++), python,
# and poppler (pdfinfo, pdffonts, pdftotext, pdftoppm) on PATH for validation:
#   choco install poppler -y        (on CI this script does it when $env:CI is "true")
# Skia is downloaded as a prebuilt binary by skia-bindings on first build
# (key ganesh-gl-jpegd-jpege-pdf-textlayout, with Ganesh GL for the window,
# exists for x86_64-pc-windows-msvc).
# Since M11 the default Windows app is the native shell (winit, Skia Ganesh over GL with the
# softbuffer CPU raster as the fallback, muda menus, AccessKit for UI Automation); see
# demo/src/shell.rs and docs/DESKTOP-GPU.md.
param([Parameter(Position = 0)][string]$Command = '')

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
Set-Location $root
# poppler output and the PDF text contain Korean and accents; keep Python off the ANSI code page.
$env:PYTHONUTF8 = '1'
$env:PYTHONIOENCODING = 'utf-8'

function Resolve-Anchored([string]$p) {
  if ([IO.Path]::IsPathRooted($p)) { return $p }
  return [IO.Path]::GetFullPath((Join-Path $root $p))
}

$pdf = Resolve-Anchored $(if ($env:STAVRO_PDF) { $env:STAVRO_PDF } else { 'dist/windows/Stavro-Graphics-M0-windows.pdf' })
$archive = Resolve-Anchored $(if ($env:STAVRO_ARCHIVE) { $env:STAVRO_ARCHIVE } else { 'dist/windows/stavro-graphics-demo-windows-x86_64.zip' })
$m4Dir = Resolve-Anchored $(if ($env:STAVRO_M4) { $env:STAVRO_M4 } else { 'dist/windows/m4' })
$m5Dir = Resolve-Anchored $(if ($env:STAVRO_M5) { $env:STAVRO_M5 } else { 'dist/windows/m5' })
$m6Dir = Resolve-Anchored $(if ($env:STAVRO_M6) { $env:STAVRO_M6 } else { 'dist/windows/m6' })
$m7Dir = Resolve-Anchored $(if ($env:STAVRO_M7) { $env:STAVRO_M7 } else { 'dist/windows/m7' })
$m8Dir = Resolve-Anchored $(if ($env:STAVRO_M8) { $env:STAVRO_M8 } else { 'dist/windows/m8' })
$m9Dir = Resolve-Anchored $(if ($env:STAVRO_M9) { $env:STAVRO_M9 } else { 'dist/windows/m9' })
$m11Dir = Resolve-Anchored $(if ($env:STAVRO_M11) { $env:STAVRO_M11 } else { 'dist/windows/m11' })
$targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $root 'target' }

# Run a native command and fail visibly on a non-zero exit status.
function Invoke-Native([string]$exe, [string[]]$arguments) {
  & $exe @arguments
  if ($LASTEXITCODE -ne 0) { throw "$exe $($arguments -join ' ') failed with exit code $LASTEXITCODE" }
}

function Get-Python {
  foreach ($n in 'python', 'python3', 'py') {
    if (Get-Command $n -ErrorAction SilentlyContinue) { return $n }
  }
  throw 'python not found on PATH.'
}

function Install-Poppler {
  if (Get-Command pdfinfo -ErrorAction SilentlyContinue) { return }
  if ($env:CI -eq 'true' -and (Get-Command choco -ErrorAction SilentlyContinue)) {
    Write-Host '== installing poppler with Chocolatey (CI)'
    Invoke-Native 'choco' @('install', 'poppler', '-y', '--no-progress')
    # Pick up the shims chocolatey just wrote without a new shell.
    $env:PATH = "$env:ChocolateyInstall\bin;$env:PATH"
    if ($env:GITHUB_PATH) { Add-Content -Path $env:GITHUB_PATH -Value "$env:ChocolateyInstall\bin" }
  }
  if (-not (Get-Command pdfinfo -ErrorAction SilentlyContinue)) {
    throw 'pdfinfo not found on PATH. Install poppler (choco install poppler -y).'
  }
}

# Run the exe from an unrelated cwd (fonts are embedded), write placements JSON
# (UTF-8, no BOM) and the PDF, then validate with poppler.
function Export-AndValidate([string]$exe, [string]$pdfPath) {
  Install-Poppler
  $cwd = Join-Path ([IO.Path]::GetTempPath()) ("stavro-cwd-" + [guid]::NewGuid())
  New-Item -ItemType Directory -Path $cwd | Out-Null
  try {
    New-Item -ItemType Directory -Force -Path (Split-Path $pdfPath) | Out-Null
    if (Test-Path $pdfPath) { Remove-Item -Force $pdfPath }
    $placements = Join-Path $cwd 'placements.json'
    Push-Location $cwd
    try {
      $out = & $exe '--export-pdf' $pdfPath
      if ($LASTEXITCODE -ne 0) { throw "$exe --export-pdf failed with exit code $LASTEXITCODE" }
    } finally { Pop-Location }
    [IO.File]::WriteAllText($placements, (($out | Out-String).Trim() + "`n"), (New-Object Text.UTF8Encoding($false)))
    if (-not (Test-Path $pdfPath) -or (Get-Item $pdfPath).Length -eq 0) { throw "no PDF written to $pdfPath" }
    Invoke-Native (Get-Python) @('-I', (Join-Path $root 'scripts/validate-pdf.py'), $pdfPath, $placements)
  } finally {
    Remove-Item -Recurse -Force $cwd -ErrorAction SilentlyContinue
  }
}

function Invoke-Check {
  Install-Poppler   # the PDF test shells out to poppler
  Invoke-Native 'cargo' @('fmt', '--all', '--', '--check')
  Invoke-Native 'cargo' @('clippy', '--workspace', '--all-targets', '--locked', '--', '-D', 'warnings')
  Invoke-Native 'cargo' @('build', '--workspace', '--locked')
  Invoke-Native 'cargo' @('test', '--workspace', '--locked')
  # The Windows app without the native menu (drawn toolbar strip) still builds cleanly.
  Invoke-Native 'cargo' @('clippy', '--locked', '-p', 'stavro-graphics-demo', '--no-default-features', '--features', 'window', '--all-targets', '--', '-D', 'warnings')
}

# The demo has a Cargo profile of its own (Cargo.toml); its program then goes to
# target/release, where everything here and in CI expects it.
function Build-Demo {
  Invoke-Native 'cargo' @('build', '--profile', 'demo', '--locked', '-p', 'stavro-graphics-demo')
  $rel = Join-Path $targetDir 'release'
  New-Item -ItemType Directory -Force -Path $rel | Out-Null
  Copy-Item -Force (Join-Path $targetDir 'demo/stavro-graphics-demo.exe') $rel
}

# M11: every step runs even when an earlier one fails, so the report folder
# holds all the evidence; the command fails if any step did.
function Invoke-M11 {
  Build-Demo
  $exe = Join-Path $targetDir 'release/stavro-graphics-demo.exe'
  New-Item -ItemType Directory -Force -Path $m11Dir | Out-Null
  $failed = @()
  $steps = [ordered]@{
    'shell smoke' = { Invoke-Native $exe @('--shell-smoke', $m11Dir) | Out-Null }
    'UI Automation' = {
      # A watchdog: a UI test that hangs must fail, not stall the job.
      $uia = Start-Process -FilePath 'powershell' -NoNewWindow -PassThru -ArgumentList @(
        '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $PSScriptRoot 'windows-uia.ps1'),
        '-Exe', $exe, '-OutDir', $m11Dir)
      $null = $uia.Handle
      if (-not $uia.WaitForExit(300000)) {
        Stop-Process -Id $uia.Id -Force -ErrorAction SilentlyContinue
        Get-Process -Name 'stavro-graphics-demo' -ErrorAction SilentlyContinue | Stop-Process -Force
        throw 'windows-uia.ps1 did not finish in 5 minutes (killed)'
      }
      if ($uia.ExitCode -ne 0) { throw "windows-uia.ps1 failed with exit code $($uia.ExitCode)" }
    }
    'integration check' = { Invoke-Native $exe @('--integration-check', $m11Dir) }
    'regression check' = { Invoke-Native $exe @('--regression-check', $m11Dir) }
  }
  foreach ($name in $steps.Keys) {
    Write-Host "== M11 $name"
    try { & $steps[$name] } catch { [Console]::Error.WriteLine("M11 $name FAILED: $($_.Exception.Message)"); $failed += $name }
  }
  if ($failed.Count) { throw "M11 failed: $($failed -join ', ')" }
  Write-Host "M11 reports: $m11Dir"
}

function Invoke-Export {
  Build-Demo
  Export-AndValidate (Join-Path $targetDir 'release/stavro-graphics-demo.exe') $pdf
  Write-Host "PDF: $pdf"
}

function Invoke-Package {
  Build-Demo
  $name = 'stavro-graphics-demo'
  $work = Join-Path ([IO.Path]::GetTempPath()) ("stavro-pkg-" + [guid]::NewGuid())
  try {
    $stage = Join-Path $work "stage/$name"
    New-Item -ItemType Directory -Force -Path $stage, (Split-Path $archive), (Split-Path $pdf) | Out-Null
    $rel = Join-Path $targetDir 'release'
    Copy-Item (Join-Path $rel "$name.exe") $stage
    # Any DLLs the build left beside the exe (Skia is linked statically, so usually none).
    Get-ChildItem -Path $rel -Filter '*.dll' -File -ErrorAction SilentlyContinue | Copy-Item -Destination $stage
    # Fonts are embedded in the exe; ship them and their licences alongside for redistribution.
    Copy-Item -Recurse (Join-Path $root 'skia/assets/fonts') (Join-Path $stage 'fonts')
    foreach ($f in 'LICENSE-MIT', 'LICENSE-APACHE', 'THIRD-PARTY-NOTICES') { Copy-Item (Join-Path $root $f) $stage }
    foreach ($f in $archive, $pdf) { if (Test-Path $f) { Remove-Item -Force $f } }
    Compress-Archive -Path $stage -DestinationPath $archive -CompressionLevel Optimal
    # Extract outside the checkout and run the extracted exe from an unrelated cwd.
    $extract = Join-Path $work 'extract'
    Expand-Archive -Path $archive -DestinationPath $extract
    $exe = Join-Path $extract "$name/$name.exe"
    if (-not (Test-Path $exe)) { throw "extracted archive has no $name.exe" }
    Export-AndValidate $exe $pdf
    # M2: the animation checks (controlled clock), run by the packaged exe.
    Push-Location $work
    try { Invoke-Native $exe @('--motion-check') } finally { Pop-Location }
    # M3: the viewport checks (controlled clock), run by the packaged exe.
    Push-Location $work
    try { Invoke-Native $exe @('--viewport-check') } finally { Pop-Location }
    # M4: the vector path checks; saves this runner's gallery capture and report.
    Push-Location $work
    try { Invoke-Native $exe @('--paths-check', $m4Dir) } finally { Pop-Location }
    # M5: the image and offscreen checks; saves the board capture and report.
    Push-Location $work
    try { Invoke-Native $exe @('--images-check', $m5Dir) } finally { Pop-Location }
    # M6: the nested-view checks; saves the desk capture and report.
    Push-Location $work
    try { Invoke-Native $exe @('--nested-check', $m6Dir) } finally { Pop-Location }
    # M7: the page curl checks; saves the curl captures and report.
    Push-Location $work
    try { Invoke-Native $exe @('--curl-check', $m7Dir) } finally { Pop-Location }
    # M8: the rich text checks; saves the text captures, report and geometry.
    Push-Location $work
    try { Invoke-Native $exe @('--text-check', $m8Dir) } finally { Pop-Location }
    # M9: the print checks; saves the PDFs, PNGs and report, then poppler
    # reopens and measures them.
    Push-Location $work
    try { Invoke-Native $exe @('--print-check', $m9Dir) | Out-Null } finally { Pop-Location }
    Invoke-Native (Get-Python) @('-I', (Join-Path $root 'scripts/validate-print.py'), $m9Dir, (Join-Path $m9Dir 'poppler-check.json'))
    if (-not ((Get-Item $archive).Length -gt 0 -and (Get-Item $pdf).Length -gt 0)) { throw 'empty archive or PDF' }
    Write-Host "Archive: $archive"
    Write-Host "PDF: $pdf"
  } finally {
    Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
  }
}

try {
  switch ($Command) {
    'check' { Invoke-Check }
    'export' { Invoke-Export }
    'package' { Invoke-Package }
    'm11' { Invoke-M11 }
    default { [Console]::Error.WriteLine("usage: windows.ps1 {check|export|package|m11}"); exit 2 }
  }
} catch {
  [Console]::Error.WriteLine("error: $($_.Exception.Message)")
  exit 1
}
