param([string]$App, [string]$Out)
$ErrorActionPreference = 'Stop'
$references = 'System', 'System.Core', 'System.Drawing', 'System.Windows.Forms', 'UIAutomationClient', 'UIAutomationTypes', 'WindowsBase'
Add-Type -Path "$PSScriptRoot/Desktop.cs" -ReferencedAssemblies $references
New-Item -ItemType Directory -Force $Out | Out-Null

$step = 0
function Shot($name) {
  $script:step++
  [Desktop]::Shot("$Out/$('{0:d2}' -f $script:step)-$name.png")
}
function Center($rect) { return [int]($rect.X + $rect.Width / 2), [int]($rect.Y + $rect.Height / 2) }
function Check($condition, $message) {
  if (-not $condition) { throw $message }
  "ok: $message"
}
function Until($condition, $message) {
  foreach ($i in 1..50) {
    if (& $condition) { "ok: $message"; return }
    Start-Sleep -Milliseconds 100
  }
  throw $message
}
function DragIn($name, $expected) {
  $x, $y = Center ([Desktop]::Find($name, 15000))
  DragFrom $x $y $name $expected
}
function DragFrom($x, $y, $name, $expected) {
  [Desktop]::Move($x, $y)
  [Desktop]::Press()
  [Desktop]::Glide($x, $y, ($x + 40), ($y + 10), 6)
  [Desktop]::Shake(($x + 40), ($y + 10))
  Until { [Desktop]::PocketVisible($id) } "shaking $name opens Pocket"
  Start-Sleep -Milliseconds 900
  Shot "shaken-$name"
  $toX, $toY = Center ([Desktop]::InPocket($id, $script:card, 8000))
  [Desktop]::Glide(($x + 40), ($y + 10), $toX, $toY, 20)
  Start-Sleep -Milliseconds 300
  Shot "over-$name"
  [Desktop]::Release()
  $null = [Desktop]::InPocket($id, $expected, 8000)
  $script:card = $expected
  "ok: $name dropped, $expected"
  Start-Sleep -Milliseconds 700
  Shot "added-$name"
}

$folder = Join-Path $env:RUNNER_TEMP 'pocket qa'
New-Item -ItemType Directory -Force "$folder/source", "$folder/taken" | Out-Null
Set-Content "$folder/source/drag-me.txt" 'pocket'
Copy-Item "$PSScriptRoot/../../src-tauri/icons/128x128@2x.png" "$folder/picture.png"
Set-Content "$folder/page.html" '<!doctype html><title>Pocket page</title><body style="font:24px sans-serif"><img src="picture.png" width="160" alt="Pocket picture"><p><a href="https://example.org/pocket">Pocket link</a></p><p>Plain words for a selection test</p></body>'

function StopApp() {
  Get-Process clipleaf, msedgewebview2 -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep 3
}

$name = [IO.Path]::GetFileNameWithoutExtension($App)
StopApp
Start-Process $App
Start-Sleep 12
StopApp
Get-Process $name -ErrorAction SilentlyContinue | Stop-Process -Force
$settings = "$env:APPDATA/app.clipleaf.preview/settings.json"
$saved = Get-Content $settings -Raw | ConvertFrom-Json
$saved.settings.onboardingCompleted = $true
[IO.File]::WriteAllText($settings, ($saved | ConvertTo-Json -Depth 20))

$process = Start-Process $App -PassThru
$id = $process.Id
$card = 'Pocket'
try {
  Start-Sleep 12
  Check (-not $process.HasExited) 'ClipLeaf starts'
  [Desktop]::HideOthers($id)
  $address = "file:///$("$folder/page.html".Replace('\', '/').Replace(' ', '%20'))"
  Start-Process msedge.exe "--no-first-run --force-renderer-accessibility --user-data-dir=`"$folder/edge`" $address"
  [Desktop]::Place('Pocket page', 500, 0, 520, 420)
  Start-Process explorer.exe "`"$folder\taken`""
  [Desktop]::Place('taken', 0, 370, 500, 340)
  Start-Process explorer.exe "`"$folder\source`""
  [Desktop]::Place('source', 0, 0, 500, 360)
  Start-Sleep 4
  Shot 'ready'

  if ($env:QA_MODE -eq 'tall') { [Desktop]::Place('Pocket page', 500, 0, 520, 740); Start-Sleep 2 }
  "plain $([Desktop]::Find('Plain words for a selection test', 15000))"
  $x, $y = Center ([Desktop]::Find('Plain words for a selection test', 15000))
  if ($env:QA_MODE -eq 'skip') { $x, $y = 760, 30 }
  [Desktop]::Move($x, $y)
  [Desktop]::Press()
  [Desktop]::Shake($x, $y)
  Start-Sleep -Milliseconds 600
  Check (-not [Desktop]::PocketVisible($id)) 'selecting text does not open Pocket'
  [Desktop]::Release()

  $front = [Desktop]::Foreground()
  "file $([Desktop]::Find('drag-me', 15000)) picture $([Desktop]::Find('Pocket picture', 15000))"
  if ($env:QA_TEXT -ne '100') {
    [Desktop]::Place('Pocket page', 500, 0, 520, 740)
    Start-Sleep 2
    "front $([Desktop]::Foreground()) picture $([Desktop]::Find('Pocket picture', 15000))"
    DragIn 'Pocket picture' 'Pocket, picture.png'
    "one $([Desktop]::InPocket($id, $card, 5000))"
    [Desktop]::List($id)
    DragIn 'Pocket link' 'Pocket, 2 items'
    $x, $y = Center ([Desktop]::InPocket($id, $card, 5000))
    [Desktop]::Move($x, ($y - 10))
    [Desktop]::Press()
    [Desktop]::Release()
    Start-Sleep -Milliseconds 900
    "spread $([Desktop]::InPocket($id, $card, 5000))"
    foreach ($button in 'Copy', 'Close') {
      $x, $y = Center ([Desktop]::InPocket($id, $button, 5000))
      [Desktop]::Move($x, $y)
      [Desktop]::Press()
      [Desktop]::Release()
      if ($button -eq 'Copy') { $null = [Desktop]::InPocket($id, 'Pocket, Copied', 5000); Start-Sleep 2; 'ok: copied' }
    }
    Until { -not [Desktop]::PocketVisible($id) } 'the close button closes Pocket'
    return
  }
  DragIn 'drag-me' 'Pocket, drag-me.txt'
  DragIn 'Pocket picture' 'Pocket, 2 files'
  DragIn 'Pocket link' 'Pocket, 3 items'
  Check ([Desktop]::Foreground() -ne 'ClipLeaf') "focus stays outside Pocket ($front)"

  $x, $y = Center ([Desktop]::InPocket($id, $card, 5000))
  [Desktop]::Move($x, ($y - 10))
  [Desktop]::Press()
  [Desktop]::Release()
  Start-Sleep -Milliseconds 900
  $rect = [Desktop]::InPocket($id, $card, 5000)
  Shot 'expanded'
  "card $rect"
  [Desktop]::List($id)
  Check ($rect.Width -gt 250) 'clicking the pile spreads it out'

  $x, $y = Center ([Desktop]::InPocket($id, 'Copy', 5000))
  [Desktop]::Move($x, $y)
  [Desktop]::Press()
  [Desktop]::Release()
  $null = [Desktop]::InPocket($id, 'Pocket, Copied', 5000)
  Shot 'copied'
  $copied = @(Get-Clipboard -Format FileDropList | ForEach-Object { Split-Path $_ -Leaf })
  Check ($copied.Count -eq 3) "copy puts 3 files on the clipboard ($copied)"
  Start-Sleep 2

  $rect = [Desktop]::InPocket($id, $card, 5000)
  [Desktop]::Move([int]($rect.X + $rect.Width / 2), [int]($rect.Y + 14))
  [Desktop]::Press()
  [Desktop]::Release()
  Start-Sleep -Milliseconds 900
  $x, $y = Center ([Desktop]::InPocket($id, $card, 5000))
  [Desktop]::Move($x, ($y - 10))
  [Desktop]::Press()
  [Desktop]::Glide($x, ($y - 10), 330, 600, 30)
  Start-Sleep -Milliseconds 500
  Shot 'dragging-out'
  [Desktop]::Release()
  Until { -not [Desktop]::PocketVisible($id) } 'Pocket closes after everything is dragged out'
  Until { @(Get-ChildItem "$folder/taken").Count -eq 3 } 'all items arrive in the folder'
  Shot 'taken'
  Get-ChildItem "$folder/taken" | ForEach-Object { "$($_.Name) $($_.Length)" }
  Check (Test-Path "$folder/taken/drag-me.txt") 'the original file arrives'

  Set-Clipboard 'Words kept in history'
  Start-Sleep 2
  Start-Process $App
  $card = 'Pocket'
  $null = [Desktop]::Find('Words kept in history', 10000)
  $bar = [Desktop]::Bounds('ClipLeaf QuickBar')
  DragFrom ([int]$bar.X + 150) ([int]$bar.Y + 121) 'history' 'Pocket, *'
  $x, $y = Center ([Desktop]::InPocket($id, 'Pocket, *', 5000))
  [Desktop]::Move($x, $y)
  $x, $y = Center ([Desktop]::InPocket($id, 'Close', 5000))
  [Desktop]::Move($x, $y)
  [Desktop]::Press()
  [Desktop]::Release()
  Until { -not [Desktop]::PocketVisible($id) } 'the close button closes Pocket'
  Check (-not $process.HasExited) 'ClipLeaf is still running'
} catch {
  Shot 'failed'
  throw
} finally {
  [Desktop]::List($id)
  Stop-Process -Id $id -ErrorAction SilentlyContinue
  Copy-Item "$env:LOCALAPPDATA/app.clipleaf.preview/logs/*" $Out -ErrorAction SilentlyContinue
}
