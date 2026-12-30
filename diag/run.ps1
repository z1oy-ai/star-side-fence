Add-Type @"
using System; using System.Runtime.InteropServices;
public class W {
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string n);
  [DllImport("user32.dll")] public static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, IntPtr l, uint f, uint t, out IntPtr r);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
}
"@
$cdb = "C:\Program Files (x86)\Windows Kits\10\Debuggers\x64\cdb.exe"
"cdb: $(Test-Path $cdb)"
$p = Start-Process -PassThru .\target\release\star-side-fence.exe
$hung = $false
foreach ($i in 1..30) {
  Start-Sleep -Seconds 2
  if ($p.HasExited) { "EXITED code $($p.ExitCode)"; break }
  if ($i % 3 -eq 0) { [W]::SetCursorPos(40, 300) | Out-Null } else { [W]::SetCursorPos(600, 300) | Out-Null }
  $h = [W]::FindWindow("SidebarWidget", [NullString]::Value)
  $r = [IntPtr]::Zero
  $sw = [Diagnostics.Stopwatch]::StartNew()
  $ok = [W]::SendMessageTimeout($h, 0, 0, 0, 0, 4000, [ref]$r)
  $p.Refresh()
  "t=$($i*2)s window=$h answer=$($ok -ne [IntPtr]::Zero) ms=$($sw.ElapsedMilliseconds) cpu=$($p.CPU) mem=$($p.WorkingSet64)"
  if ($h -ne [IntPtr]::Zero -and $ok -eq [IntPtr]::Zero) { $hung = $true; break }
}
if (-not $p.HasExited) {
  "--- stacks (hung=$hung)"
  & $cdb -p $p.Id -y "$PWD\target\release;$PWD\target\release\deps" -c "~*kc 40; !runaway; qd"
  Stop-Process -Id $p.Id -Force
}
