# Capture real screenshots of ModCheckpoint's own window (PrintWindow, so other windows are never captured).
# Usage: scripts/capture-window.ps1 -Exe path\to\modcheckpoint.exe -DataDir demo\data -Out docs\img -Views timeline,changes,compare,storage
param(
  [Parameter(Mandatory)] [string]$Exe,
  [Parameter(Mandatory)] [string]$DataDir,
  [Parameter(Mandatory)] [string]$Out,
  [string[]]$Views = @("timeline"),
  [int]$WaitSeconds = 7
)
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Win {
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
  [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int attr, out RECT r, int size);
  public struct RECT { public int L, T, R, B; }
}
"@
[Win]::SetProcessDpiAwarenessContext([IntPtr]-4) | Out-Null   # per-monitor v2
New-Item -ItemType Directory -Force $Out | Out-Null
$Views = $Views | ForEach-Object { $_ -split "," } | Where-Object { $_ }
foreach ($view in $Views) {
  $fileName = ($view -replace "[:]", "-") + ".png"
  $env:MODCHECKPOINT_DATA_DIR = $DataDir
  $env:MODCHECKPOINT_START_VIEW = $view
  $p = Start-Process -FilePath $Exe -PassThru
  $h = [IntPtr]::Zero
  for ($i = 0; $i -lt 60 -and $h -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 250; $p.Refresh(); $h = $p.MainWindowHandle }
  Start-Sleep -Seconds $WaitSeconds
  $r = New-Object Win+RECT
  [Win]::DwmGetWindowAttribute($h, 9, [ref]$r, 16) | Out-Null   # extended frame bounds (no shadow)
  $w = $r.R - $r.L; $hh = $r.B - $r.T
  $full = New-Object Win+RECT; [Win]::GetWindowRect($h, [ref]$full) | Out-Null
  $bmp = New-Object System.Drawing.Bitmap ($full.R - $full.L), ($full.B - $full.T)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $hdc = $g.GetHdc(); [Win]::PrintWindow($h, $hdc, 2) | Out-Null; $g.ReleaseHdc($hdc); $g.Dispose()
  $crop = $bmp.Clone((New-Object System.Drawing.Rectangle ($r.L - $full.L), ($r.T - $full.T), $w, $hh), $bmp.PixelFormat)
  $crop.Save((Join-Path $Out $fileName), [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose(); $crop.Dispose()
  Stop-Process -Id $p.Id -Force
  Write-Output "captured $view ($w x $hh)"
  Start-Sleep -Milliseconds 800
}
