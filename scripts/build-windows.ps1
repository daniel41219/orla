# Gera o instalador do Windows sem gravar no programa os caminhos (e o nome) de quem compilou.
$ErrorActionPreference = "Stop"
$cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE ".cargo" }
$root = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$sep = [char]0x1f
$env:CARGO_ENCODED_RUSTFLAGS = @(
    "--remap-path-prefix=$env:USERPROFILE=home",
    "--remap-path-prefix=$cargo=cargo",
    "--remap-path-prefix=$root=orla",
    "-Clink-arg=/PDBALTPATH:%_PDB%"
) -join $sep
Set-Location $root
npm run build
exit $LASTEXITCODE
