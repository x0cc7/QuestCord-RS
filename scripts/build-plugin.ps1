param(
   [string]$Out,
   [string]$PluginPack = $env:SUNBIRD_PLUGIN_PACK
)

$ErrorActionPreference = "Stop"
$root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
if (-not $Out) { $Out = Join-Path $root "dist" }
$plugin = Join-Path $root "questcord"

if (-not $PluginPack) {
   $candidates = @(
      (Join-Path $root "..\..\..\..\sunbird\target\release\plugin-pack.exe"),
      (Join-Path $env:USERPROFILE "Documents\sunbird\target\release\plugin-pack.exe")
   )
   $PluginPack = $candidates | Where-Object { Test-Path $_ } | Select-Object -First 1
}
if (-not $PluginPack) {
   $cmd = Get-Command plugin-pack -ErrorAction SilentlyContinue
   if ($cmd) { $PluginPack = $cmd.Source }
}
if (-not $PluginPack -or -not (Test-Path $PluginPack)) {
   Write-Error "plugin-pack not found. Set SUNBIRD_PLUGIN_PACK or build it in the Sunbird checkout (cargo build --release -p plugin-pack)."
}

if (-not $env:WASM_OPT) {
   $cmd = Get-Command wasm-opt -ErrorAction SilentlyContinue
   if (-not $cmd) {
      Write-Warning "wasm-opt is not on PATH and WASM_OPT is not set. Install Binaryen (npm install binaryen) and set WASM_OPT to its wasm-opt(.cmd) shim."
   }
}

New-Item -ItemType Directory -Force -Path $Out | Out-Null
& $PluginPack $plugin --out $Out
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Get-ChildItem $Out -Filter "questcord.wasm" | Select-Object FullName, Length, LastWriteTime
