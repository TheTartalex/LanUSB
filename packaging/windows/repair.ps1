# Ripara LanUSB: scarica da GitHub l'ultima versione pubblicata, ne controlla
# l'impronta SHA-256 e la installa sopra, tenendo ruolo e impostazioni.
# Si apre con repair.bat (che chiede l'amministratore). -S: senza attesa finale.
param([switch]$S)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
$from = 'https://github.com/TheTartalex/USB_SHARE_ON_LAN/releases/latest/download'
$it = (Get-UICulture).TwoLetterISOLanguageName -eq 'it'
function Say([string]$i, [string]$e) { Write-Host $(if ($it) { $i } else { $e }) }
function Stop-Here([string]$i, [string]$e) { throw $(if ($it) { $i } else { $e }) }

# Cinque tentativi: GitHub ogni tanto chiude la connessione a metà.
function Get-It([string]$name, [string]$to) {
  for ($n = 1; ; $n++) {
    try {
      $curl = Join-Path $env:SystemRoot 'System32\curl.exe'
      if (Test-Path $curl) {
        # Riprende da dove era arrivato e mostra l'avanzamento.
        & $curl -fL --connect-timeout 20 -C - --progress-bar -o $to "$from/$name"
        if ($LASTEXITCODE -ne 0) { throw "curl $LASTEXITCODE" }
      } else {
        Invoke-WebRequest -UseBasicParsing -Uri "$from/$name" -OutFile $to
      }
      return
    } catch {
      if ($n -ge 5) { Stop-Here "Non riesco a scaricare da GitHub ($_). Controlla Internet e riprova." "Cannot download from GitHub ($_). Check the Internet connection and try again." }
      Start-Sleep -Seconds (3 * $n)
    }
  }
}

$code = 0
# Una cartella che solo gli amministratori possono scrivere: nessuno cambia il
# file tra il controllo e l'avvio.
$dir = Join-Path $env:SystemRoot ('Temp\LanUSB-repair-' + [guid]::NewGuid().ToString('N'))
try {
  $cpu = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
  $arch = if ($cpu -eq 'ARM64') { 'arm64' } else { 'x64' }
  New-Item -ItemType Directory $dir | Out-Null
  Say "Cerco l'ultima versione di LanUSB..." 'Looking for the latest LanUSB...'
  $sums = Join-Path $dir 'SHA256SUMS.txt'
  Get-It 'SHA256SUMS.txt' $sums
  $line = @(Get-Content $sums | Where-Object { $_ -match "^[0-9a-fA-F]{64} [ *]LanUSB-Setup-[0-9.]+-$arch\.exe$" })[0]
  if (-not $line) { Stop-Here "Nell'ultima versione non c'e' un installer per questo PC ($arch)." "The latest version has no installer for this PC ($arch)." }
  $want = $line.Substring(0, 64)
  $name = $line.Substring(66)
  $exe = Join-Path $dir $name
  Say "Scarico $name..." "Downloading $name..."
  Get-It $name $exe
  if ((Get-FileHash -Algorithm SHA256 $exe).Hash -ne $want) { Stop-Here 'Il file scaricato non e'' quello pubblicato: non lo installo.' 'The downloaded file is not the published one: not installing it.' }
  Say 'Installo: ci vuole qualche minuto, le impostazioni restano...' 'Installing: it takes a few minutes, your settings are kept...'
  $p = Start-Process -FilePath $exe -ArgumentList '/S', '/UPDATE', '/DETACHED' -Wait -PassThru
  if ($p.ExitCode -ne 0) { Stop-Here "L'installazione non e' riuscita (codice $($p.ExitCode))." "The installation failed (code $($p.ExitCode))." }
  Say 'Fatto: LanUSB e'' di nuovo a posto.' 'Done: LanUSB is back in order.'
} catch {
  Write-Host "$_" -ForegroundColor Red
  $code = 1
} finally {
  Remove-Item -Recurse -Force $dir -ErrorAction SilentlyContinue
}
if (-not $S) { Start-Sleep -Seconds $(if ($code) { 60 } else { 8 }) }
exit $code
