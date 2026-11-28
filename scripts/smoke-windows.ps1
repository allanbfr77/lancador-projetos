# Teste real no Windows: abre o app gerado, usa o atalho global, busca um projeto,
# escolhe o script "dev" com Tab e confere que o terminal rodou o comando na pasta.
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$out = Join-Path $root 'smoke-out'
New-Item -ItemType Directory -Force $out | Out-Null

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class K {
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
}
"@
function Shot($name) {
  $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
  $bmp.Save((Join-Path $out "$name.png"))
  $g.Dispose(); $bmp.Dispose()
}
function Down($vk) { [K]::keybd_event($vk, 0, 0, [UIntPtr]::Zero) }
function Up($vk) { [K]::keybd_event($vk, 0, 2, [UIntPtr]::Zero) }
function Press($vk) { Down $vk; Start-Sleep -Milliseconds 40; Up $vk; Start-Sleep -Milliseconds 60 }
function TypeText($s) { foreach ($c in $s.ToUpper().ToCharArray()) { Press ([byte][char]$c) } }

# Projetos de exemplo
$fx = Join-Path $env:RUNNER_TEMP 'meus projetos'
$alvo = Join-Path $fx 'alvo-teste'
New-Item -ItemType Directory -Force $alvo, (Join-Path $fx 'outro\src') | Out-Null
@{ name = 'alvo-teste'; scripts = [ordered]@{ dev = "node -e `"require('fs').writeFileSync('marker.txt', process.cwd())`""; build = 'echo build' } } |
  ConvertTo-Json | Set-Content -Encoding utf8 (Join-Path $alvo 'package.json')
"[package]`nname = `"outro`"`nversion = `"0.1.0`"" | Set-Content (Join-Path $fx 'outro\Cargo.toml')
'fn main() {}' | Set-Content (Join-Path $fx 'outro\src\main.rs')

# Configuração: raiz = projetos de exemplo, terminal = PowerShell (o runner não tem Windows Terminal)
$cfgDir = Join-Path ([Environment]::GetFolderPath('ApplicationData')) 'LancadorDeProjetos'
New-Item -ItemType Directory -Force $cfgDir | Out-Null
@{ roots = @($fx); settings = @{ terminal = 'powershell' } } | ConvertTo-Json -Depth 5 |
  Set-Content -Encoding utf8 (Join-Path $cfgDir 'config.json')

$exe = Join-Path $root 'src-tauri\target\release\lancador-projetos.exe'
"Tamanho do executável: {0:N1} MB" -f ((Get-Item $exe).Length / 1MB)
$app = Start-Process $exe -PassThru
Start-Sleep -Seconds 8
if ($app.HasExited) { throw "O app fechou sozinho (código $($app.ExitCode))" }
$app.Refresh()
"Memória do processo principal: {0:N0} MB" -f ($app.WorkingSet64 / 1MB)
Shot '1-janela-principal'

# Atalho global Ctrl+Alt+Espaço
Down 0x11; Down 0x12; Press 0x20; Up 0x12; Up 0x11
Start-Sleep -Milliseconds 1500
Shot '2-busca-rapida'
TypeText 'alvo'
Start-Sleep -Milliseconds 400
Press 0x09   # Tab = primeiro script (dev)
Start-Sleep -Milliseconds 300
Shot '3-script-escolhido'
Press 0x0D   # Enter

$marker = Join-Path $alvo 'marker.txt'
$t = [Diagnostics.Stopwatch]::StartNew()
while (-not (Test-Path $marker) -and $t.Elapsed.TotalSeconds -lt 60) { Start-Sleep -Milliseconds 500 }
Start-Sleep -Seconds 1
Shot '4-terminal-aberto'

$cfg = Get-Content (Join-Path $cfgDir 'config.json') -Raw | ConvertFrom-Json
"Recentes: " + ($cfg.recents | ForEach-Object { "$($_.path) -> $($_.command)" }) -join '; '

Stop-Process -Id $app.Id -Force -ErrorAction SilentlyContinue

if (-not (Test-Path $marker)) { throw 'O terminal não rodou "npm run dev" (marker.txt não apareceu).' }
$cwd = Get-Content $marker -Raw
"marker.txt: $cwd"
if ($cwd -ne $alvo) { throw "Comando rodou na pasta errada: $cwd" }
if ($cfg.recents[0].command -ne 'npm run dev') { throw 'Recentes não registrou o comando.' }
'OK: atalho global, busca rápida, scripts do package.json e terminal na pasta funcionando.'
