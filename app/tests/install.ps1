# Builds two versions with a throwaway key, installs the first, updates it to the second, and takes it off again.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Add-Type -AssemblyName System.Windows.Forms
$work = Join-Path $env:RUNNER_TEMP 'installers'
New-Item -ItemType Directory -Force $work | Out-Null
$cli = '@tauri-apps/cli@2.13.1'
npx -y $cli signer generate --ci -f -w "$work/key" | Out-Null
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content -Raw "$work/key"
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ''

function Build($version) {
    @{
        version = $version
        bundle = @{ createUpdaterArtifacts = $true }
        plugins = @{ updater = @{
            pubkey = Get-Content -Raw "$work/key.pub"
            endpoints = @('http://127.0.0.1:8099/latest.json')
            dangerousInsecureTransportProtocol = $true
        } }
    } | ConvertTo-Json -Depth 5 | Set-Content "$work/config.json"
    Push-Location app
    npx -y $cli build --ci --config "$work/config.json"
    Pop-Location
    Copy-Item "target/release/bundle/nsis/*_${version}_x64-setup.exe" "$work/$version.exe"
    Copy-Item "target/release/bundle/nsis/*_${version}_x64-setup.exe.sig" "$work/$version.sig"
}
function Offer($signature) {
    @{ version = '99.0.0'; platforms = @{ 'windows-x86_64' = @{ url = 'http://127.0.0.1:8099/99.0.0.exe'; signature = Get-Content -Raw "$work/$signature.sig" } } } |
        ConvertTo-Json -Depth 5 | Set-Content "$work/latest.json"
}
function Installed { (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\CLI Desktop' -ErrorAction SilentlyContinue).DisplayVersion }
function Must($ok, $what) { if ($ok) { "ok: $what" } else { throw "failed: $what. Installed: $(Installed)" } }
function Press($keys) { [System.Windows.Forms.SendKeys]::SendWait($keys); Start-Sleep -Milliseconds 700 }

Build '98.0.0'
Build '99.0.0'
Start-Process "$work/98.0.0.exe" /S -Wait
$env:APP = "$env:LOCALAPPDATA\CLI Desktop\cli-desktop.exe"
Must (Test-Path $env:APP) 'it installs without administrator rights'
$licences = "$env:LOCALAPPDATA\CLI Desktop\licences"
foreach ($f in 'CLI Desktop.txt', 'Hack.md', 'libraries.txt') { Must (Test-Path "$licences\$f") "it comes with $f" }
& "$PSScriptRoot/windows.ps1"

$server = Start-Process python '-m', 'http.server', '8099', '--bind', '127.0.0.1', '--directory', $work -PassThru -WindowStyle Hidden
$env:CLI_DESKTOP_DIR = Join-Path $env:RUNNER_TEMP 'cli-desktop-test'
$own = Join-Path $env:CLI_DESKTOP_DIR 'notes'
Offer '98.0.0' # the wrong signature for this file
Start-Process $env:APP
Opened
Press 'update{ENTER}'
Start-Sleep 12
Must ((Installed) -eq '98.0.0' -and (Get-Process cli-desktop)) 'an update with the wrong signature is refused'
Offer '99.0.0'
Press 'update{ENTER}'
for ($i = 0; $i -lt 60 -and (Installed) -ne '99.0.0'; $i++) { Start-Sleep 1 }
Must ((Installed) -eq '99.0.0') 'update installs the new version'
Start-Sleep 8
Must (@(Get-Process cli-desktop -ErrorAction SilentlyContinue).Count -eq 1) 'the new version opens by itself'
Must ((Get-Content -Raw "$own/*.json") -match 'from the desk') 'notes are still there after the update'
Press 'quit{ENTER}'
Start-Sleep 3
Stop-Process $server.Id
Start-Process "$env:LOCALAPPDATA\CLI Desktop\uninstall.exe" /S -Wait
Start-Sleep 5
Must (-not (Test-Path $env:APP)) 'it can be taken off'
Must (-not (Test-Path $licences)) 'the licences go with it'
Must ((Get-Content -Raw "$own/*.json") -match 'from the desk') 'taking it off leaves the notes'
