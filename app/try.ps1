# Tries the application in its real window; the report and a picture go to trial/.
param($exe)
New-Item -ItemType Directory -Force trial | Out-Null
$env:POPTUNE_SELFTEST = (Resolve-Path trial).Path
$p = Start-Process (Resolve-Path $exe).Path -PassThru
$null = $p.Handle
for ($i = 0; $i -lt 180 -and -not (Test-Path trial/result.txt); $i++) { Start-Sleep 1 }
Start-Sleep 2
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$m = New-Object System.Drawing.Bitmap $b.Width, $b.Height
[System.Drawing.Graphics]::FromImage($m).CopyFromScreen($b.Location, [System.Drawing.Point]::Empty, $b.Size)
$m.Save("$pwd/trial/window.png")
Get-Content trial/result.txt
"::notice::" + ((Get-Content trial/result.txt) -join "%0A")
$small = New-Object System.Drawing.Bitmap $m, 1000, ([int](1000 * $b.Height / $b.Width))
$small.Save("$pwd/trial/small.jpg", [System.Drawing.Imaging.ImageFormat]::Jpeg)
"::notice title=picture::" + [Convert]::ToBase64String([IO.File]::ReadAllBytes("$pwd/trial/small.jpg"))
if (-not $p.WaitForExit(60000)) { $p.Kill(); throw "it did not stop" }
if ($p.ExitCode -ne 0) { throw "exit code $($p.ExitCode)" }
