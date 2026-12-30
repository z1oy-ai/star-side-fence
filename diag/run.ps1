Add-Type @"
using System; using System.Runtime.InteropServices;
public class W {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string n);
  [DllImport("user32.dll")] public static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, IntPtr l, uint f, uint t, out IntPtr r);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, IntPtr e);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  public struct R { public int l, t, r, b; }
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
"@
$cdb = "C:\Program Files (x86)\Windows Kits\10\Debuggers\x64\cdb.exe"
"cdb: $(Test-Path $cdb)"
function Ping($h) { $r=[IntPtr]::Zero; [W]::SendMessageTimeout($h,0,0,0,0,5000,[ref]$r) -ne [IntPtr]::Zero }
[W]::SetProcessDPIAware() | Out-Null
function Click($x,$y) { [W]::SetCursorPos($x,$y)|Out-Null; Start-Sleep -Milliseconds 300; [W]::mouse_event(2,0,0,0,0); [W]::mouse_event(4,0,0,0,0) }
function Drag([int]$x,[int]$y,[int]$dx,[int]$dy) { [W]::SetCursorPos($x,$y)|Out-Null; Start-Sleep -Milliseconds 300; [W]::mouse_event(2,0,0,0,0); foreach($i in 1..10){ [W]::SetCursorPos($x+[int]($dx*$i/10), $y+[int]($dy*$i/10))|Out-Null; [W]::mouse_event(1,0,0,0,0); Start-Sleep -Milliseconds 40 }; [W]::mouse_event(4,0,0,0,0) }
function Edge { Get-Process msedge -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1 }
function Show($label) { $e = Edge; if (-not $e) { "$label : no edge window"; return }; $r = New-Object W+R; [W]::GetWindowRect($e.MainWindowHandle,[ref]$r)|Out-Null; "$label : $($r.r-$r.l)x$($r.b-$r.t) at $($r.l),$($r.t) title=$($e.MainWindowTitle)"; return }
Set-Content "$env:APPDATA\sidebar_settings.txt" "cover=0`nnews=0`nnotify=0"
Set-Content "$env:APPDATA\sidebar_feed.txt" "1"
$p = Start-Process -PassThru .\target\release\star-side-fence.exe
Start-Sleep 5
$h = [W]::FindWindow("SidebarWidget", [NullString]::Value)
$rc = New-Object W+R; [W]::GetWindowRect($h, [ref]$rc) | Out-Null
$x = [int](($rc.l + $rc.r) / 2)
Click $x ($rc.t + 45)
Start-Sleep 2
[W]::GetWindowRect($h, [ref]$rc) | Out-Null
"panel $($rc.l),$($rc.t),$($rc.r),$($rc.b)"
Get-Content "$env:APPDATA\sidebar_items.txt" -ErrorAction SilentlyContinue
# кнопка чата — последняя
Click $x ($rc.b - 55)
Start-Sleep 15
Show "opened"
$e = Edge
if ($e) {
  $r = New-Object W+R; [W]::GetWindowRect($e.MainWindowHandle,[ref]$r)|Out-Null
  Drag ($r.r-3) ([int](($r.t+$r.b)/2)) 150 0;  Start-Sleep 1; Show "after right drag"
  Drag ([int](($r.l+$r.r)/2)) ($r.b-3) 0 (-150); Start-Sleep 1; Show "after bottom drag"
  Drag ($r.r-12) ([int](($r.t+$r.b)/2)) 150 0;  Start-Sleep 1; Show "after inner drag"
  Click ([int]($r.l+150)) ($r.t+15); [W]::mouse_event(2,0,0,0,0); [W]::mouse_event(4,0,0,0,0); Start-Sleep 1; Show "after title double click"
  foreach ($off in 1,3,5,7,9) {
  $e = Edge; if (-not $e) { break }
  $r = New-Object W+R; [W]::GetWindowRect($e.MainWindowHandle,[ref]$r)|Out-Null
  Drag ($r.r-$off) (($r.t+$r.b)/2) 100 0; Start-Sleep 1; Show "locked drag right-$off"
}
  $e = Edge; $r = New-Object W+R; [W]::GetWindowRect($e.MainWindowHandle,[ref]$r)|Out-Null; Drag (($r.l+$r.r)/2) ($r.t+15) 120 60; Start-Sleep 1; Show "locked moved by title"
}
Stop-Process -Id $p.Id -Force
Stop-Process -Name msedge -Force -ErrorAction SilentlyContinue; Start-Sleep 3
Start-Process "C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe" "--app=https://claude.ai/new --user-data-dir=$env:TEMP\control --window-size=440,700 --window-position=104,20 --no-first-run"
Start-Sleep 12
Show "control opened"
foreach ($off in 1,3,5,7,9) {
  $e = Edge; if (-not $e) { break }
  $r = New-Object W+R; [W]::GetWindowRect($e.MainWindowHandle,[ref]$r)|Out-Null
  Drag ($r.r-$off) (($r.t+$r.b)/2) 100 0; Start-Sleep 1; Show "control drag right-$off"
}
