# Baixa as listas EasyList e EasyPrivacy para src-tauri/lists/.
# Elas entram no app na próxima compilação e ampliam muito o bloqueio.
$ErrorActionPreference = "Stop"
$dest = Join-Path $PSScriptRoot "..\src-tauri\lists"
$lists = @{
  "easylist.txt"    = "https://easylist.to/easylist/easylist.txt"
  "easyprivacy.txt" = "https://easylist.to/easylist/easyprivacy.txt"
}
foreach ($name in $lists.Keys) {
  Write-Host "Baixando $name..."
  Invoke-WebRequest -Uri $lists[$name] -OutFile (Join-Path $dest $name) -UseBasicParsing
}
Write-Host "Pronto. Rode 'npm run dev' ou 'npm run build' de novo."
