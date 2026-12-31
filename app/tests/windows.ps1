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

function global:Shot($name) {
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

# The first start can take much longer on a busy computer, and whatever is typed before then goes to another program.
# By its exact name, since the panel is a window of the same program.
Add-Type -Namespace U -Name W -MemberDefinition '[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(IntPtr c, string name); [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr w);'
function global:Opened { # install.ps1 uses it too
    for ($i = 0; $i -lt 90 -and -not [U.W]::IsWindowVisible([U.W]::FindWindow([IntPtr]::Zero, 'CLI Desktop')); $i++) { Start-Sleep 1 }
    if ($i -ge 90) { Shot 'closed'; throw 'failed: the window did not open' }
    "the window opened after $i s"
    Start-Sleep 5
}

$app = Start-Process $exe -PassThru
Opened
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
# What is selected in another program becomes a note, and what was on the clipboard is still there after.
Set-Clipboard 'was here before'
$pad = Join-Path $dir 'words.txt'
'picked in notepad' | Set-Content -NoNewline $pad
$np = Start-Process notepad $pad -PassThru
Start-Sleep 4
Press '^a'
Press '^%n'
Start-Sleep 5
Shot '6-saved'
Must ((Texts) -contains 'picked in notepad') 'selected text is saved as a note'
Must ((Get-Clipboard) -eq 'was here before') 'the clipboard is put back'
Stop-Process $np.Id -ErrorAction SilentlyContinue
Start-Process $exe
Start-Sleep 2
Press 'task ring the coater fri 2pm{ENTER}'
Press 'panel{ENTER}'
Press 'shortcut ctrl{+}alt{+}t = task from a shortcut{ENTER}'
Start-Sleep 2
Must ((Get-Content -Raw $file) -match '"due":"\d{4}-\d\d-\d\dT14:00"') 'a task can be due at a time'
Shot '7-panel'
Add-Type -Namespace U -Name M -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y); [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, int e);'
[U.M]::SetCursorPos(789, 56) | Out-Null
[U.M]::mouse_event(2, 0, 0, 0, 0); [U.M]::mouse_event(4, 0, 0, 0, 0)
Start-Sleep 3
Must ((Get-Content -Raw $file | ConvertFrom-Json).items.Where({ $_.id -eq 'a' }).done) 'a click on the panel ticks a task'
Press '^%t'
Start-Sleep 4
Must ((Texts) -contains 'from a shortcut') 'a shortcut of the user runs a command'
Start-Process $exe
Start-Sleep 2
# Marking what was done on an earlier day: on the seven days of one task, and in the list for one day.
function Days($text) { @((Get-Content -Raw $file | ConvertFrom-Json).items | Where-Object { $_.text -eq $text -and -not $_.deleted } | ForEach-Object { $_.finished }) -join ' ' }
$one = (Get-Date).AddDays(-1).ToString('yyyy-MM-dd')
$two = (Get-Date).AddDays(-2).ToString('yyyy-MM-dd')
Press 'task sweep every day{ENTER}'
Press 'did sweep{ENTER}'
Press '{LEFT} '
Shot '8-days'
Start-Sleep 3
Must ((Days 'sweep') -eq $two) 'the day picker marks an earlier day'
Press '{ESC}'
Press 'y'
Press ' '
Press '{ESC}{ESC}'
Start-Sleep 3
Must ((Days 'sweep') -eq "$two $one") 'y opens the day picker on a task'
Press 'did{ENTER}'
Press ' '
Shot '9-did'
Start-Sleep 3
Must ((Days 'from the desk') -eq $one) 'did lists the tasks to mark for yesterday'
Press '^z'
Press '{ESC}'
Start-Sleep 3
Must ((Days 'from the desk') -eq '') 'marking an earlier day can be undone'
Press 'alias pad = notepad{ENTER}'
$before = @(Get-Process notepad -ErrorAction SilentlyContinue).Count
Press 'pad{ENTER}'
Start-Sleep 4
Shot '10-opened'
$now = @(Get-Process notepad -ErrorAction SilentlyContinue)
Must ($now.Count -gt $before) 'a program opens by name'
$now | Stop-Process
Start-Process $exe
Start-Sleep 2
Press 'quit{ENTER}'
Must ($app.WaitForExit(5000)) 'quit closes it'
