Add-Type @"
using System; using System.Runtime.InteropServices;
public class W {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string n);
  [DllImport("user32.dll")] public static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, IntPtr l, uint f, uint t, out IntPtr r);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, IntPtr e);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  public struct R { public int l, t, r, b; }
}
"@
$cdb = "C:\Program Files (x86)\Windows Kits\10\Debuggers\x64\cdb.exe"
"cdb: $(Test-Path $cdb)"
function Ping($h) { $r=[IntPtr]::Zero; [W]::SendMessageTimeout($h,0,0,0,0,5000,[ref]$r) -ne [IntPtr]::Zero }
foreach ($cfg in @("glass=0`ncover=2", "glass=1`ncover=2", "glass=2`ncover=1", "glass=3`ncover=0`ndock=1")) {
  Set-Content "$env:APPDATA\sidebar_settings.txt" $cfg
  $p = Start-Process -PassThru .\target\release\star-side-fence.exe
  Start-Sleep 12
  $h = [W]::FindWindow("SidebarWidget", [NullString]::Value)
  $rc = New-Object W+R; [W]::GetWindowRect($h, [ref]$rc) | Out-Null
  "== $($cfg -replace "`n",' ') rect=$($rc.l),$($rc.t),$($rc.r),$($rc.b)"
  $x = [int](($rc.l + $rc.r) / 2); $y = $rc.t + 50
  $ok = $true
  foreach ($i in 1..12) {
    [W]::SetCursorPos($x, $y) | Out-Null
    [W]::mouse_event(2,0,0,0,0); [W]::mouse_event(4,0,0,0,0)
    Start-Sleep -Milliseconds 800
    foreach ($k in 1..6) { [W]::SetCursorPos($x, $y + $k * 70) | Out-Null; Start-Sleep -Milliseconds 150 }
    $ok = Ping $h
    if (-not $ok -or $p.HasExited) { break }
  }
  $p.Refresh()
  "answer=$ok exited=$($p.HasExited) code=$($p.ExitCode) cpu=$($p.CPU) mem=$($p.WorkingSet64)"
  if (-not $p.HasExited) {
    if (-not $ok) { & $cdb -p $p.Id -y "$PWD\target\release" -c "~*kc 40; qd" }
    Stop-Process -Id $p.Id -Force
    Start-Sleep 2
  }
}
