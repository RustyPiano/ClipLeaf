param([string]$Out)
$ErrorActionPreference = 'Stop'
$references = 'System', 'System.Core', 'System.Drawing', 'System.Windows.Forms', 'UIAutomationClient', 'UIAutomationTypes', 'WindowsBase'
Add-Type -Path "$PSScriptRoot/Desktop.cs" -ReferencedAssemblies $references
New-Item -ItemType Directory -Force $Out | Out-Null

function Center($rect) { return [int]($rect.X + $rect.Width / 2), [int]($rect.Y + $rect.Height / 2) }

$folder = Join-Path $env:TEMP 'pocket probe'
New-Item -ItemType Directory -Force $folder | Out-Null
Set-Content "$folder/drag-me.txt" 'pocket'
Start-Process explorer.exe "`"$folder`""
Start-Sleep 6
[Desktop]::Shot("$Out/explorer.png")
try {
  $x, $y = Center ([Desktop]::Find('drag-me.txt', 15000))
  [Desktop]::Probe('explorer file', $x, $y)
} catch { "explorer: $_" }
try {
  $title = [Desktop]::Find('pocket probe', 5000)
  "title $title"
  [Desktop]::Probe('explorer title', [int]$title.X + 5, [int]$title.Y + 5)
} catch { "title: $_" }

$page = "$folder/page.html"
Copy-Item "$PSScriptRoot/../../../src-tauri/icons/128x128@2x.png" "$folder/picture.png"
Set-Content $page '<!doctype html><title>Pocket page</title><body style="font:24px sans-serif"><img src="picture.png" alt="Pocket picture"><p><a href="https://example.org/pocket">Pocket link</a></p><p>Plain words for a selection test</p></body>'
Start-Process msedge.exe "--no-first-run --force-renderer-accessibility --user-data-dir=`"$folder/edge`" --window-position=40,40 --window-size=900,700 `"file:///$($page.Replace('\', '/').Replace(' ', '%20'))`""
Start-Sleep 8
[Desktop]::Shot("$Out/edge.png")
foreach ($name in 'Pocket picture', 'Pocket link', 'Plain words for a selection test') {
  try {
    $x, $y = Center ([Desktop]::Find($name, 15000))
    [Desktop]::Probe("edge $name", $x, $y)
  } catch { "edge $name : $_" }
}
[Desktop]::Shot("$Out/after.png")
