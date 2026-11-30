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
  # Cópia reduzida em base64 no log, para revisar sem baixar artefatos.
  $small = New-Object System.Drawing.Bitmap $bmp, ([int]($b.Width * 0.6)), ([int]($b.Height * 0.6))
  $ms = New-Object System.IO.MemoryStream
  $small.Save($ms, [System.Drawing.Imaging.ImageFormat]::Jpeg)
  "IMG-BEGIN $name"
  [Convert]::ToBase64String($ms.ToArray())
  "IMG-END"
  $small.Dispose(); $ms.Dispose(); $g.Dispose(); $bmp.Dispose()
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
# Ecossistema: alvo-teste chama o servidor do "segundo" (porta 4567)
New-Item -ItemType Directory -Force (Join-Path $alvo 'src') | Out-Null
"export const API = 'http://localhost:4567/';" | Set-Content -Encoding utf8 (Join-Path $alvo 'src\api.js')
"[package]`nname = `"outro`"`nversion = `"0.1.0`"" | Set-Content (Join-Path $fx 'outro\Cargo.toml')
'fn main() {}' | Set-Content (Join-Path $fx 'outro\src\main.rs')
$segundo = Join-Path $fx 'segundo'
New-Item -ItemType Directory -Force $segundo | Out-Null
@{ name = 'segundo'; scripts = [ordered]@{ dev = "node -e `"require('fs').writeFileSync('marker.txt', process.cwd()); require('http').createServer((q, r) => r.end('ok')).listen(4567)`"" } } |
  ConvertTo-Json | Set-Content -Encoding utf8 (Join-Path $segundo 'package.json')

# Configuração: raiz = projetos de exemplo, terminal = PowerShell (o runner não tem Windows Terminal)
$cfgDir = Join-Path ([Environment]::GetFolderPath('ApplicationData')) 'LancadorDeProjetos'
New-Item -ItemType Directory -Force $cfgDir | Out-Null
@{
  roots    = @($fx)
  settings = @{ terminal = 'powershell'; startWithWindows = $true }
  profiles = @(@{ id = 't1'; name = 'Perfil Teste'; items = @(
        @{ project = $segundo; command = 'npm run dev' },
        @{ project = (Join-Path $fx 'outro'); command = '' }
      ) })
} | ConvertTo-Json -Depth 6 |
  Set-Content -Encoding utf8 (Join-Path $cfgDir 'config.json')

$exe = Join-Path $root 'src-tauri\target\release\lancador-projetos.exe'
"Tamanho do executável: {0:N1} MB" -f ((Get-Item $exe).Length / 1MB)
$app = Start-Process $exe -PassThru
Start-Sleep -Seconds 8
if ($app.HasExited) { throw "O app fechou sozinho (código $($app.ExitCode))" }
$app.Refresh()
"Memória do processo principal: {0:N0} MB" -f ($app.WorkingSet64 / 1MB)
Shot '1-janela-principal'

# Iniciar com o Windows: o app grava a entrada em HKCU\...\Run com --minimized
$run = Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$auto = $run.PSObject.Properties | Where-Object { "$($_.Value)" -like '*lancador-projetos.exe*' } | Select-Object -First 1
"Início com o Windows: $($auto.Name) = $($auto.Value)"

# Atalho global Ctrl+Alt+P
Down 0x11; Down 0x12; Press 0x50; Up 0x12; Up 0x11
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

# Perfil pela busca rápida: abre os dois terminais; o "segundo" sobe um servidor na porta 4567
Down 0x11; Down 0x12; Press 0x50; Up 0x12; Up 0x11
Start-Sleep -Milliseconds 1200
TypeText 'perfil'
Start-Sleep -Milliseconds 400
Shot '5-busca-perfil'
Press 0x0D
$marker2 = Join-Path $segundo 'marker.txt'
$t = [Diagnostics.Stopwatch]::StartNew()
while (-not (Test-Path $marker2) -and $t.Elapsed.TotalSeconds -lt 60) { Start-Sleep -Milliseconds 500 }
$porta = $false
for ($i = 0; $i -lt 10 -and -not $porta; $i++) {
  try { $porta = (Invoke-WebRequest -UseBasicParsing http://127.0.0.1:4567 -TimeoutSec 5).StatusCode -eq 200 } catch { Start-Sleep -Milliseconds 500 }
}
"Servidor do perfil respondendo na 4567: $porta"
# Traz a janela principal para ver "rodando :4567" e o rodapé
$sh = New-Object -ComObject WScript.Shell
[void]$sh.AppActivate($app.Id)
Start-Sleep -Seconds 5
Shot '6-rodando-com-porta'

# Aba Ecossistema (Ctrl+2): alvo-teste → segundo pela porta 4567
Down 0x11; Press 0x32; Up 0x11
Start-Sleep -Seconds 5
Shot '6b-ecossistema'
Down 0x11; Press 0x31; Up 0x11
Start-Sleep -Milliseconds 500

# Fechar a janela deixa o app na bandeja
[void]$app.CloseMainWindow()
Start-Sleep -Seconds 2
$app.Refresh()
$naBandeja = -not $app.HasExited
"Continua rodando na bandeja depois de fechar a janela: $naBandeja"
Shot '7-janela-fechada'

Stop-Process -Id $app.Id -Force -ErrorAction SilentlyContinue
if ($auto) { Remove-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name $auto.Name -ErrorAction SilentlyContinue }
Get-Process node -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

if (-not (Test-Path $marker)) { throw 'O terminal não rodou "npm run dev" (marker.txt não apareceu).' }
$cwd = Get-Content $marker -Raw
"marker.txt: $cwd"
if ($cwd -ne $alvo) { throw "Comando rodou na pasta errada: $cwd" }
if ($cfg.recents[0].command -ne 'npm run dev') { throw 'Recentes não registrou o comando.' }
if (-not (Test-Path $marker2)) { throw 'O perfil não abriu o terminal do projeto "segundo".' }
if ((Get-Content $marker2 -Raw) -ne $segundo) { throw 'O perfil rodou na pasta errada.' }
if (-not $porta) { throw 'O servidor aberto pelo perfil não respondeu na porta 4567.' }
if (-not $auto -or "$($auto.Value)" -notlike '*--minimized*') { throw 'Não registrou o início com o Windows.' }
if (-not $naBandeja) { throw 'Fechar a janela encerrou o app em vez de ir para a bandeja.' }
'OK: atalho global, busca rápida, scripts do package.json, terminal na pasta e perfis, início com o Windows e bandeja funcionando.'
