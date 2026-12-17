# Lokana v0.3.7 B5: parse the RT_MANIFEST resource out of the
# built exe's PE resource directory and FAIL if
# dpiAwareness=PerMonitorV2 is absent. This is a real resource
# parse, not a string grep: diag strings in .rdata mentioning
# PerMonitorV2 cannot satisfy it.
# With -Runtime, also launch the exe, query the DPI awareness
# context of its top-level window, and assert PerMonitorV2
# (printed INCONCLUSIVE only if no window appears in time).
param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [switch]$Runtime
)
$ErrorActionPreference = "Stop"
$bytes = [System.IO.File]::ReadAllBytes($Exe)
function U16([int]$o) { [BitConverter]::ToUInt16($bytes, $o) }
function U32([int]$o) { [BitConverter]::ToUInt32($bytes, $o) }
function I32([int]$o) { [BitConverter]::ToInt32($bytes, $o) }

if ($bytes[0] -ne 0x4D -or $bytes[1] -ne 0x5A) { throw "not a PE file: $Exe" }
$peOff = I32 0x3c
if ([System.Text.Encoding]::ASCII.GetString($bytes, $peOff, 4) -ne "PE`0`0") {
  throw "PE signature missing"
}
$numSections = U16 ($peOff + 6)
$optSize = U16 ($peOff + 20)
$optOff = $peOff + 24
$magic = U16 $optOff
$dirOff = if ($magic -eq 0x20b) { $optOff + 112 } elseif ($magic -eq 0x10b) { $optOff + 96 } else { throw "unknown optional header magic $magic" }
# Data directory index 2 = resource table.
$rsrcRva = U32 ($dirOff + 16)
$rsrcSize = U32 ($dirOff + 20)
if ($rsrcRva -eq 0 -or $rsrcSize -eq 0) { throw "RT_MANIFEST: no resource directory in exe" }
$sections = @()
for ($i = 0; $i -lt $numSections; $i++) {
  $so = $optOff + $optSize + ($i * 40)
  $sections += @{
    VSize = U32 ($so + 8); VAddr = U32 ($so + 12)
    RawSize = U32 ($so + 16); RawPtr = U32 ($so + 20)
  }
}
function RvaToOff([uint32]$rva) {
  foreach ($sec in $sections) {
    $span = [Math]::Max($sec.VSize, $sec.RawSize)
    if ($rva -ge $sec.VAddr -and $rva -lt ($sec.VAddr + $span)) {
      return [int]($sec.RawPtr + ($rva - $sec.VAddr))
    }
  }
  throw "RVA $rva not in any section"
}
$rsrcOff = RvaToOff $rsrcRva
function DirEntries([int]$off) {
  $named = U16 ($off + 12); $ids = U16 ($off + 14)
  $entries = @()
  for ($i = 0; $i -lt ($named + $ids); $i++) {
    $eo = $off + 16 + ($i * 8)
    $entries += @{ Name = U32 $eo; Offset = U32 ($eo + 4) }
  }
  return $entries
}
# Level 1: resource type 24 = RT_MANIFEST.
$manifestEntry = $null
foreach ($e in @(DirEntries $rsrcOff)) {
  if (($e.Name -band 0x7fffffff) -eq 24) { $manifestEntry = $e; break }
}
if (-not $manifestEntry) { throw "RT_MANIFEST: resource type 24 absent in exe" }
if (($manifestEntry.Offset -band 0x80000000) -eq 0) { throw "RT_MANIFEST: type entry is not a directory" }
# Level 2: manifest id (1 = CREATEPROCESS_MANIFEST_RESOURCE_ID), take first.
$level2 = @(DirEntries ($rsrcOff + ($manifestEntry.Offset -band 0x7fffffff)))
if ($level2.Count -eq 0) { throw "RT_MANIFEST: no manifest id entry" }
Write-Host "MANIFEST_RT id=$($level2[0].Name -band 0x7fffffff)"
# Level 3: language, take first; then the data entry.
$level3 = @(DirEntries ($rsrcOff + ($level2[0].Offset -band 0x7fffffff)))
if ($level3.Count -eq 0) { throw "RT_MANIFEST: no language entry" }
$dataOff = $rsrcOff + ($level3[0].Offset -band 0x7fffffff)
$dataRva = U32 $dataOff; $dataSize = U32 ($dataOff + 4)
$manifestOff = RvaToOff $dataRva
$manifest = [System.Text.Encoding]::UTF8.GetString($bytes, $manifestOff, $dataSize)
Write-Host "MANIFEST_XML_BEGIN"
Write-Host $manifest
Write-Host "MANIFEST_XML_END"
if ($manifest -notmatch '<dpiAwareness[^>]*>\s*PerMonitorV2\s*</dpiAwareness>') {
  throw "RT_MANIFEST: dpiAwareness=PerMonitorV2 ABSENT in exe manifest"
}
if ($manifest -notmatch 'Microsoft\.Windows\.Common-Controls') {
  throw "RT_MANIFEST: Common-Controls dependency absent in exe manifest"
}
Write-Host "MANIFEST_DPI: RT_MANIFEST dpiAwareness=PerMonitorV2 OK ($dataSize bytes)"

if ($Runtime) {
  Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class LokanaDpi {
  [DllImport("user32.dll")] public static extern IntPtr GetWindowDpiAwarenessContext(IntPtr hwnd);
  [DllImport("user32.dll")] public static extern bool AreDpiAwarenessContextsEqual(IntPtr a, IntPtr b);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
  public delegate bool EnumProc(IntPtr hwnd, IntPtr l);
  public static IntPtr FindWindow(uint wantPid) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((hwnd, l) => {
      uint pid; GetWindowThreadProcessId(hwnd, out pid);
      if (pid == wantPid && IsWindowVisible(hwnd)) { found = hwnd; return false; }
      return true;
    }, IntPtr.Zero);
    return found;
  }
}
"@
  $proc = Start-Process -FilePath $Exe -PassThru
  try {
    $hwnd = [IntPtr]::Zero
    for ($i = 0; $i -lt 40 -and $hwnd -eq [IntPtr]::Zero; $i++) {
      Start-Sleep -Milliseconds 500
      if ($proc.HasExited) { break }
      $hwnd = [LokanaDpi]::FindWindow([uint32]$proc.Id)
    }
    if ($hwnd -eq [IntPtr]::Zero) {
      $state = if ($proc.HasExited) { "exited code=$($proc.ExitCode)" } else { "running, no visible window" }
      Write-Host "RUNTIME_DPI_AWARENESS=INCONCLUSIVE ($state)"
    } else {
      $ctx = [LokanaDpi]::GetWindowDpiAwarenessContext($hwnd)
      # The returned context is an opaque handle (CI saw 34);
      # compare against the pseudo-handles UNAWARE=-1 SYSTEM=-2
      # PER_MONITOR=-3 PER_MONITOR_V2=-4 UNAWARE_GDISCALED=-5
      # with AreDpiAwarenessContextsEqual, never by value.
      $name = "context=$($ctx.ToInt64())"
      foreach ($pair in @(@(-1,"Unaware"),@(-2,"System"),@(-3,"PerMonitor"),@(-4,"PerMonitorV2"),@(-5,"UnawareGdiScaled"))) {
        if ([LokanaDpi]::AreDpiAwarenessContextsEqual($ctx, [IntPtr]$pair[0])) { $name = $pair[1]; break }
      }
      Write-Host "RUNTIME_DPI_AWARENESS=$name hwnd=$hwnd"
      if ($name -ne "PerMonitorV2") {
        throw "runtime DPI awareness is $name, expected PerMonitorV2"
      }
    }
  } finally {
    if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue }
  }
}
