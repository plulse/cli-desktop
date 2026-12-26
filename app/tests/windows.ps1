# Uses the real program on Windows with made-up notes, and takes pictures of it.
# It tries the test build, or the program named in $env:APP.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$dir = Join-Path $env:RUNNER_TEMP 'cli-desktop-test'
$file = Join-Path $dir 'cli-notes.json'
New-Item -ItemType Directory -Force $dir, shots | Out-Null
$env:CLI_DESKTOP_DIR = $dir
'{"app":"cli-notes","version":1,"items":[{"id":"a","kind":"task","text":"from the phone","done":false,"made":1,"changed":1,"deleted":false,"due":"2027-01-05"}]}' | Set-Content -NoNewline $file
@{ file = $file } | ConvertTo-Json | Set-Content (Join-Path $dir 'settings.json')

$exe = if ($env:APP) { $env:APP } else { 'target/debug/cli-desktop.exe' }

function Shot($name) {
    $s = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $b = New-Object System.Drawing.Bitmap $s.Width, $s.Height
    [System.Drawing.Graphics]::FromImage($b).CopyFromScreen($s.Location, [System.Drawing.Point]::Empty, $s.Size)
    $b.Save((Join-Path (Resolve-Path shots) "$name.png"))
    # A small copy goes in the log, for whoever can read that and not the pictures.
    $small = New-Object System.Drawing.Bitmap $b, ([int]($s.Width * 0.75)), ([int]($s.Height * 0.75))
    $m = New-Object System.IO.MemoryStream
    $small.Save($m, [System.Drawing.Imaging.ImageFormat]::Jpeg)
    Write-Host "PICTURE $name $([Convert]::ToBase64String($m.ToArray()))"
}
function Press($keys) { [System.Windows.Forms.SendKeys]::SendWait($keys); Start-Sleep -Milliseconds 700 }
function Texts { ((Get-Content -Raw $file | ConvertFrom-Json).items | Where-Object { -not $_.deleted }).text }
function Must($ok, $what) { if ($ok) { "ok: $what" } else { Shot 'failed'; throw "failed: $what. In the file: $(Texts)" } }

$app = Start-Process $exe -PassThru
Start-Sleep 12
Shot '1-start'
Press 'task from the desk{ENTER}'
Press '25.4mm in{ENTER}'
Shot '2-main'
Start-Sleep 3
Must ((Texts) -contains 'from the desk') 'a task typed here is in the shared file'
Must ((Get-Content -Raw $file) -match '"due":"2027-01-05"') 'details from the phone are kept'
Press '^%( )'
Start-Sleep 2
Shot '3-quick'
Press 'weight 2400x1200x6 stainless x4'
Shot '4-quick-answer'
Press '^a'
Press 'note from the quick prompt{ENTER}'
Start-Sleep 4
Must ((Texts) -contains 'from the quick prompt') 'the shortcut opens the quick prompt'
Shot '5-after'
Start-Process $exe
Start-Sleep 3
Must (@(Get-Process cli-desktop).Count -eq 1) 'only one runs at a time'
Press 'quit{ENTER}'
Must ($app.WaitForExit(5000)) 'quit closes it'
