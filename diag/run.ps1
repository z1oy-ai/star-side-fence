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
[W]::SetProcessDPIAware() | Out-Null
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
function Click($x,$y) { [W]::SetCursorPos($x,$y)|Out-Null; Start-Sleep -Milliseconds 300; [W]::mouse_event(2,0,0,0,0); [W]::mouse_event(4,0,0,0,0) }
Set-Content "$env:APPDATA\sidebar_settings.txt" "dock=1`ntall=1`ncover=0`nnews=0`nnotify=0"
$p = Start-Process -PassThru .\target\release\star-side-fence.exe
Start-Sleep 8
$h = [W]::FindWindow("SidebarWidget", [NullString]::Value)
$rc = New-Object W+R
function Rect($label) { [W]::GetWindowRect($h,[ref]$rc)|Out-Null; "$label : $($rc.l),$($rc.t),$($rc.r),$($rc.b)" }
"screen : $([System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea)"
Rect "closed"
$x = [int](($rc.l + $rc.r) / 2); if ($x -lt 20) { $x = 30 }
Click $x ($rc.t + 50)
Start-Sleep 2
Rect "open"
function Shot($label) {
  $a = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $bmp = New-Object System.Drawing.Bitmap 160, $a.Height
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen(0,0,0,0,$bmp.Size)
  $ms = New-Object System.IO.MemoryStream
  $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Jpeg)
  "SHOT $label $([Convert]::ToBase64String($ms.ToArray()))"
}
Shot "full"
# тянем за нижний конец вверх
[W]::SetCursorPos(30, $rc.b - 72) | Out-Null
$end = $null
$a = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
$y0 = $a.Bottom - 30
[W]::SetCursorPos(30, $y0)|Out-Null; Start-Sleep -Milliseconds 300
[W]::mouse_event(2,0,0,0,0)
foreach($i in 1..10){ [W]::SetCursorPos(30, $y0 - [int](200*$i/10))|Out-Null; [W]::mouse_event(1,0,0,0,0); Start-Sleep -Milliseconds 60 }
[W]::mouse_event(4,0,0,0,0)
Start-Sleep 1
Rect "after drag"
Shot "short"
Get-Content "$env:APPDATA\sidebar_settings.txt" | Select-String "length|tall"
$r=[IntPtr]::Zero
"alive : $([W]::SendMessageTimeout($h,0,0,0,0,4000,[ref]$r) -ne [IntPtr]::Zero) exited=$($p.HasExited)"
Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
