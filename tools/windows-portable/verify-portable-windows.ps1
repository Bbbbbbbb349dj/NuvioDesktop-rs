[CmdletBinding(DefaultParameterSetName='Probe')]
param(
  [Parameter(Mandatory=$true, ParameterSetName='Probe')][string]$Executable,
  [Parameter(Mandatory=$true, ParameterSetName='Probe')][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$ExpectedSha256,
  [Parameter(Mandatory=$true, ParameterSetName='Probe')][string]$Media,
  [Parameter(Mandatory=$true, ParameterSetName='Probe')][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$MediaSha256,
  [Parameter(Mandatory=$true, ParameterSetName='Probe')][string]$CompressedMedia,
  [Parameter(Mandatory=$true, ParameterSetName='Probe')][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$CompressedMediaSha256,
  [Parameter(Mandatory=$true, ParameterSetName='Probe')][string]$RuntimeManifest,
  [Parameter(Mandatory=$true, ParameterSetName='Probe')][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$RuntimeManifestSha256,
  [Parameter(Mandatory=$true, ParameterSetName='Probe')][string]$NoConsoleInspector,
  [Parameter(Mandatory=$true, ParameterSetName='Probe')][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$InspectorExpectedSha256,
  [Parameter(Mandatory=$true, ParameterSetName='SelfTest')][switch]$SelfTest
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# A pure predicate shared by generated synthetic tests and the actual Win32 probe.
function Test-VisibleClient($Observation, [int]$ExpectedPid) {
  return ($Observation.Handle -ne [IntPtr]::Zero -and
    $Observation.OwnerPid -eq $ExpectedPid -and $Observation.TopLevel -and
    $Observation.Visible -and !$Observation.Minimized -and $Observation.CloakKnown -and
    !$Observation.Cloaked -and $Observation.Width -gt 0 -and $Observation.Height -gt 0 -and
    $Observation.HasTitle)
}
if ($SelfTest) {
  $prototype = @{ Handle = [IntPtr]1; OwnerPid=17; TopLevel=$true; Visible=$true;
    Minimized=$false; CloakKnown=$true; Cloaked=$false; Width=720; Height=576; HasTitle=$true }
  if (!(Test-VisibleClient $prototype 17)) { throw 'Synthetic positive case failed.' }
  foreach ($change in @(@{Handle=[IntPtr]::Zero}, @{OwnerPid=18}, @{TopLevel=$false},
      @{Visible=$false}, @{Minimized=$true}, @{CloakKnown=$false}, @{Cloaked=$true},
      @{Width=0}, @{Height=0}, @{HasTitle=$false})) {
    $state = $prototype.Clone()
    foreach ($key in $change.Keys) { $state[$key] = $change[$key] }
    if (Test-VisibleClient $state 17) { throw 'Synthetic invalid window accepted.' }
  }
  Write-Host '11/11 synthetic window-predicate cases passed (not Win32 runtime).'
  return
}

# This deliberately refuses service/session-zero or non-disposable computers.
if ($env:GITHUB_ACTIONS -cne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or
    $env:RUNNER_OS -ne 'Windows' -or $env:GITHUB_REPOSITORY -cne 'haaihond/nuvio-gpui' -or
    [Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT) {
  throw 'Requires dedicated disposable GitHub-hosted Windows runner.'
}
function Assert-NoDefaultMpv {
  foreach ($name in @('libmpv-2.dll','mpv-2.dll')) {
    if (Test-Path -LiteralPath (Join-Path 'C:\msys64\ucrt64\bin' $name)) {
      throw 'Default MSYS2 runtime exists; refuse rather than cleaning or masking fallback.'
    }
  }
}
Assert-NoDefaultMpv
$session = (Get-Process -Id $PID).SessionId
if ($session -eq 0 -or ![Environment]::UserInteractive) {
  throw 'Runner has no interactive desktop. No GUI claim.'
}
$identity = [Security.Principal.WindowsIdentity]::GetCurrent()
if (![Security.Principal.WindowsPrincipal]::new($identity).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
  throw 'Cannot install exact application firewall block. No launch.'
}
# Disallow redirected paths and probe only the known app-specific directories.
function Assert-RealPath([string]$Path) {
  $item = Get-Item -LiteralPath $Path -Force
  while ($null -ne $item) {
    if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Reparse path refused.' }
    if ($item -is [IO.FileInfo]) { $item=$item.Directory } else { $item=$item.Parent }
  }
}
$bin = Get-Item -LiteralPath $Executable -Force
if ($bin.PSIsContainer -or $bin.Name -ine 'nuvio-gpui.exe' -or $bin.FullName -notmatch '^[A-Za-z]:\\') {
  throw 'Expected exact local native executable.'
}
Assert-RealPath $bin.FullName
$runnerRoot = (Get-Item -LiteralPath $env:RUNNER_TEMP).FullName.TrimEnd('\') + '\'
if (!$bin.FullName.StartsWith($runnerRoot, [StringComparison]::OrdinalIgnoreCase)) {
  throw 'Stage verified binary in a unique RUNNER_TEMP directory first.'
}
$mediaItem = Get-Item -LiteralPath $Media -Force
$compressedItem = Get-Item -LiteralPath $CompressedMedia -Force
$runtimeItem = Get-Item -LiteralPath $RuntimeManifest -Force
Assert-RealPath $mediaItem.FullName
Assert-RealPath $compressedItem.FullName
Assert-RealPath $runtimeItem.FullName
if (!$mediaItem.FullName.StartsWith($runnerRoot,[StringComparison]::OrdinalIgnoreCase) -or
    !$compressedItem.FullName.StartsWith($runnerRoot,[StringComparison]::OrdinalIgnoreCase) -or
    $runtimeItem.Name -cne 'runtime-files.json') { throw 'Unexpected runner-only input path.' }
function Assert-VerifiedMedia {
  if ($mediaItem.PSIsContainer -or $compressedItem.PSIsContainer -or $runtimeItem.PSIsContainer -or
      $mediaItem.Name -cne 'portable-fixture.avi' -or $compressedItem.Name -cne 'portable-fixture.mp4' -or
      $mediaItem.DirectoryName -ine $compressedItem.DirectoryName -or
      $MediaSha256 -ieq $CompressedMediaSha256) { throw 'Expected separate synthetic AVI and MP4 in runner-only fixture directory.' }
  Assert-RealPath $mediaItem.FullName
  Assert-RealPath $compressedItem.FullName
  if ((Get-FileHash -LiteralPath $mediaItem.FullName -Algorithm SHA256).Hash -ine $MediaSha256 -or
      (Get-FileHash -LiteralPath $compressedItem.FullName -Algorithm SHA256).Hash -ine $CompressedMediaSha256) {
    throw 'Verified synthetic media changed.'
  }
}
Assert-VerifiedMedia
if ($runtimeItem.DirectoryName -ine $bin.DirectoryName) { throw 'Runtime inventory must be beside the staged executable.' }
if ((Get-FileHash -LiteralPath $runtimeItem.FullName -Algorithm SHA256).Hash -ine $RuntimeManifestSha256) { throw 'Staged runtime manifest digest mismatch.' }
$runtimeRows = Get-Content -LiteralPath $runtimeItem.FullName -Raw | ConvertFrom-Json
$expected = @{}
foreach ($entry in $runtimeRows.files) {
  if ($entry.name -notmatch '^(nuvio-gpui[.]exe|[a-zA-Z0-9_.+-]+[.]dll)$' -or $entry.sha256 -notmatch '^[a-f0-9]{64}$' -or $expected.ContainsKey($entry.name)) {
    throw 'Malformed staged runtime inventory.'
  }
  $candidate = Join-Path $bin.DirectoryName $entry.name
  Assert-RealPath $candidate
  if ((Get-FileHash -LiteralPath $candidate -Algorithm SHA256).Hash -ine $entry.sha256) { throw 'Staged runtime digest mismatch.' }
  $expected[$entry.name] = $entry.sha256
}
if (!$expected.ContainsKey('libmpv-2.dll') -or !$expected.ContainsKey('nuvio-gpui.exe')) { throw 'Required portable runtime inventory absent.' }
if ($expected['nuvio-gpui.exe'] -ine $ExpectedSha256) { throw 'Staged executable inventory mismatch.' }

if ((Get-FileHash -LiteralPath $bin.FullName -Algorithm SHA256).Hash -ine $ExpectedSha256) {
  throw 'Linked artifact hash mismatch; refusing launch.'
}
$inspectFile=$null
if ([bool]$NoConsoleInspector -ne [bool]$InspectorExpectedSha256) { throw 'Inspector path and digest must both be provided.' }
if ($NoConsoleInspector) {
  $inspectFile=Get-Item -LiteralPath $NoConsoleInspector -Force
  if ($inspectFile.PSIsContainer -or $inspectFile.Name -ine 'no-console.exe' -or
      !$inspectFile.FullName.StartsWith($runnerRoot,[StringComparison]::OrdinalIgnoreCase)) {
    throw 'Expected separately compiled inspector in runner temp.'
  }
  Assert-RealPath $inspectFile.FullName
  if ((Get-FileHash -LiteralPath $inspectFile.FullName -Algorithm SHA256).Hash -ine $InspectorExpectedSha256) {
    throw 'Inspector digest mismatch.'
  }
}
$profile = [Environment]::GetFolderPath('UserProfile')
$roaming = [Environment]::GetFolderPath('ApplicationData')
$local = [Environment]::GetFolderPath('LocalApplicationData')
if (!$profile -or $roaming -ne (Join-Path $profile 'AppData\Roaming') -or
    $local -ne (Join-Path $profile 'AppData\Local') -or
    $roaming -ne $env:APPDATA -or $local -ne $env:LOCALAPPDATA) {
  throw 'Unexpected known folders; no profile initialization.'
}
foreach ($path in @($profile,$roaming,$local)) { Assert-RealPath $path }
foreach ($path in @($roaming,$local)) {
  foreach ($name in @('Nuvio-rs','Nuvio','nuvio-gpui','Nuvio GPUI')) {
    if (Test-Path -LiteralPath (Join-Path $path $name)) { throw 'Existing app-specific data in runner profile.' }
  }
}

Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class NuvioWindowProbe {
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [StructLayout(LayoutKind.Sequential)] public struct Point { public int X, Y; }
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref Point p);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out Rect bounds);
  [DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr h, uint flags);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowTextLength(IntPtr h);
  [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, uint attribute, out uint value, uint size);
}
'@
function Get-Observation([Diagnostics.Process]$Process) {
  $Process.Refresh()
  $h = $Process.MainWindowHandle
  if ($h -eq [IntPtr]::Zero) { return $null }
  [uint32]$owner = 0; [uint32]$cloak = 0
  $rect = [NuvioWindowProbe+Rect]::new()
  $thread = [NuvioWindowProbe]::GetWindowThreadProcessId($h, [ref]$owner)
  if (!$thread -or ![NuvioWindowProbe]::GetClientRect($h, [ref]$rect)) { return $null }
  $result = [NuvioWindowProbe]::DwmGetWindowAttribute($h,14,[ref]$cloak,4)
  return @{ Handle=$h; OwnerPid=$owner; Width=$rect.Right-$rect.Left; Height=$rect.Bottom-$rect.Top;
    TopLevel=([NuvioWindowProbe]::GetAncestor($h,2) -eq $h); Visible=[NuvioWindowProbe]::IsWindowVisible($h);
    Minimized=[NuvioWindowProbe]::IsIconic($h); CloakKnown=($result -eq 0); Cloaked=($cloak -ne 0);
    HasTitle=([NuvioWindowProbe]::GetWindowTextLength($h) -gt 0) }
}

# Sample only the exact foreground Win32 client into an in-memory DIB; no images saved.
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class NuvioPlaybackPixels {
 [StructLayout(LayoutKind.Sequential)] struct RECT { public int Left,Top,Right,Bottom; }
 [StructLayout(LayoutKind.Sequential)] struct HEADER { public uint Size; public int Width,Height; public ushort Planes,BitCount; public uint Compression,SizeImage; public int XPels,YPels; public uint ClrUsed,ClrImportant; }
 [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] static extern bool IsIconic(IntPtr hwnd);
 [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
 [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h,uint flags);
 [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h,out uint pid);
 [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h,out RECT rect);
 [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h,uint attribute,out uint value,uint size);
 [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr h,IntPtr dc,uint flags);
 [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleDC(IntPtr h);
 [DllImport("gdi32.dll")] static extern IntPtr CreateDIBSection(IntPtr dc,ref HEADER h,uint usage,out IntPtr pixels,IntPtr section,uint offset);
 [DllImport("gdi32.dll")] static extern IntPtr SelectObject(IntPtr dc,IntPtr obj);
 [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr obj);
 [DllImport("gdi32.dll")] static extern bool DeleteDC(IntPtr dc);
 static bool Exact(IntPtr h,uint pid,out RECT rect) {
   rect=new RECT(); uint owner,cloak;
   return h!=IntPtr.Zero && GetWindowThreadProcessId(h,out owner)!=0 && owner==pid &&
      GetForegroundWindow()==h && GetAncestor(h,2)==h && IsWindowVisible(h) && !IsIconic(h) &&
      DwmGetWindowAttribute(h,14,out cloak,4)==0 && cloak==0 && GetClientRect(h,out rect);
 }
 static int Color(IntPtr data,int w,int h,double x) {
   int red=0,blue=0;
   foreach (double y in new double[]{.40,.45,.50,.55,.60}) {
     int pos=4*((int)(h*y)*w+(int)(w*x)); int b=Marshal.ReadByte(data,pos),g=Marshal.ReadByte(data,pos+1),r=Marshal.ReadByte(data,pos+2);
     if(r>170&&g<85&&b<85) red++; if(b>170&&r<85&&g<85) blue++;
   }
   return red>=4?1:blue>=4?2:0;
 }
 // Memory DIB + PrintWindow(client only), never desktop/root capture nor file.
 // A D3D renderer that cannot print a client remains unverified.
 public static int Phase(IntPtr hwnd,uint pid) {
   RECT rect,after;
   if(!Exact(hwnd,pid,out rect)) return 0;
   int w=rect.Right-rect.Left,h=rect.Bottom-rect.Top;
   if(w<160||h<90||w>4096||h>4096) return 0;
   IntPtr dc=CreateCompatibleDC(IntPtr.Zero),b=IntPtr.Zero,old=IntPtr.Zero,pixels=IntPtr.Zero;
   if(dc==IntPtr.Zero)return 0;
   try {
     HEADER header=new HEADER();header.Size=(uint)Marshal.SizeOf(typeof(HEADER));header.Width=w;header.Height=-h;header.Planes=1;header.BitCount=32;
     b=CreateDIBSection(dc,ref header,0,out pixels,IntPtr.Zero,0);
     if(b==IntPtr.Zero||pixels==IntPtr.Zero)return 0;
     old=SelectObject(dc,b);if(old==IntPtr.Zero||old.ToInt64()==-1)return 0;
     Marshal.Copy(new byte[checked(w*h*4)],0,pixels,checked(w*h*4));
     if(!PrintWindow(hwnd,dc,1)||!Exact(hwnd,pid,out after)||after.Right-after.Left!=w||after.Bottom-after.Top!=h)return 0;
     int left=Color(pixels,w,h,1.0/3),right=Color(pixels,w,h,2.0/3);
     return left==1&&right==2?1:left==2&&right==1?2:0;
   } finally { if(old!=IntPtr.Zero&&old.ToInt64()!=-1)SelectObject(dc,old);if(b!=IntPtr.Zero)DeleteObject(b);DeleteDC(dc); }
 }
}
'@
function Confirm-PortableModules($Process, [bool]$RequireMpv) {
  if ($Process.HasExited) { throw 'Application exited before runtime module check.' }
  Assert-NoDefaultMpv
  $seen = $false
  $windows = [Environment]::GetFolderPath('Windows')
  $systemPaths = @((Join-Path $windows 'System32')+'\', (Join-Path $windows 'WinSxS')+'\')
  $Process.Refresh()
  if ($Process.MainModule.FileName -ine $bin.FullName -or @($Process.Modules).Count -lt 1) { throw 'App module identity unavailable.' }
  foreach ($module in $Process.Modules) {
    $item = Get-Item -LiteralPath $module.FileName -Force
    Assert-RealPath $item.FullName
    # Nothing from global MSYS2/PATH/other application directories is accepted.
    if ($item.DirectoryName -ieq $bin.DirectoryName) {
      if (!$expected.ContainsKey($item.Name) -or
          (Get-FileHash -LiteralPath $item.FullName -Algorithm SHA256).Hash -ine $expected[$item.Name]) {
        throw 'Unexpected or changed adjacent loaded module.'
      }
      if ($item.Name -ieq 'libmpv-2.dll') { $seen=$true }
    } else {
      if ($expected.ContainsKey($item.Name)) { throw 'Packaged module resolved outside package.' }
      if ($item.Name -match '^(?:vcruntime[0-9]|msvcp[0-9]|msvcr[0-9]|concrt[0-9]|libmpv|libgcc|libstdc\+\+|libwinpthread|avcodec|avformat|avutil|swresample|swscale)') {
        throw 'Non-inbox media/compiler runtime loaded from host.'
      }
      if (!($systemPaths | Where-Object { $item.FullName.StartsWith($_,[StringComparison]::OrdinalIgnoreCase) })) {
        throw 'Native module loaded outside approved portable/system directories.'
      }
    }
  }
  if ($RequireMpv -and !$seen) { throw 'Exact adjacent libmpv module was not loaded at actual video frame time.' }
}
# Refuse to alter policy or disable safeguards. A local block must be effective in
# every active profile. An existing broad allow cannot override an explicit block.
$profiles = @(Get-NetFirewallProfile -PolicyStore ActiveStore)
if ($profiles.Count -ne 3 -or @($profiles | Where-Object { $_.Enabled -ne 'True' -or $_.AllowLocalFirewallRules -eq 'False' }).Count) {
  throw 'Firewall disabled or prohibits local rules; no launch.'
}
$ruleId = 'Nuvio-GPUI-disposable-probe-' + [Guid]::NewGuid().ToString('N')
if (Get-NetFirewallRule -Name $ruleId -PolicyStore PersistentStore -ErrorAction SilentlyContinue) { throw 'Rule collision.' }
$created = $false; $child = $null
try {
  # The rule is scoped only to this exact verified binary. No other policy changes.
  $null = New-NetFirewallRule -Name $ruleId -DisplayName $ruleId -PolicyStore PersistentStore -Direction Outbound -Action Block -Enabled True -Profile Any -Program $bin.FullName
  $created = $true
  $active = @(Get-NetFirewallRule -Name $ruleId -PolicyStore ActiveStore)
  if ($active.Count -ne 1 -or $active[0].Enabled -ne 'True' -or $active[0].Direction -ne 'Outbound' -or $active[0].Action -ne 'Block' -or $active[0].Profile -ne 'Any') { throw 'Exact outbound rule not active.' }
  $filter = Get-NetFirewallApplicationFilter -AssociatedNetFirewallRule $active[0]
  if ($filter.Program -ine $bin.FullName) { throw 'Rule program mismatch.' }
  # Start the verified executable directly, with no inherited CI access variables,
  # no shell, no arguments and no hidden-window or headless switch. The new
  # process keeps the real interactive Windows desktop/session and known folders.
  $windows = [Environment]::GetFolderPath('Windows')
  if (!$windows -or $windows -notmatch '^[A-Za-z]:\\') { throw 'Unexpected Windows directory.' }
  Assert-RealPath $windows
  $system32 = Join-Path $windows 'System32'
  Assert-RealPath $system32
  $tempPath = Join-Path $runnerRoot ('nuvio-probe-tmp-' + [Guid]::NewGuid().ToString('N'))
  $null = New-Item -ItemType Directory -Path $tempPath
  Assert-RealPath $tempPath
  foreach ($launchMode in @('no-argument','raw-avi','h264-aac-mp4')) {
  $mediaMode = $launchMode -ne 'no-argument'
  $currentMedia = if ($launchMode -eq 'raw-avi') { $mediaItem } elseif ($launchMode -eq 'h264-aac-mp4') { $compressedItem } else { $null }
  Assert-NoDefaultMpv
  Assert-VerifiedMedia
  if ((Get-FileHash -LiteralPath $runtimeItem.FullName -Algorithm SHA256).Hash -ine $RuntimeManifestSha256) {
    throw 'Runtime inventory changed.'
  }
  $startInfo = [Diagnostics.ProcessStartInfo]::new()
  $startInfo.FileName = $bin.FullName
  $startInfo.WorkingDirectory = $bin.DirectoryName
  $startInfo.UseShellExecute = $false
  if ($mediaMode) { $startInfo.ArgumentList.Add($currentMedia.FullName) }
  $startInfo.Environment.Clear()
  $environment = @{
    SystemRoot=$windows; WINDIR=$windows; SystemDrive=([IO.Path]::GetPathRoot($windows).TrimEnd('\'));
    PATH=($system32 + ';' + $windows); USERPROFILE=$profile; APPDATA=$roaming;
    LOCALAPPDATA=$local; TEMP=$tempPath; TMP=$tempPath; LANG='en_US.UTF-8'
  }
  foreach ($key in $environment.Keys) { $startInfo.Environment[$key] = $environment[$key] }
  # Drain both application streams to the null stream; never display, save,
  # forward or upload runtime log bytes. This also avoids pipe-buffer stalls.
  $startInfo.RedirectStandardOutput = $true
  $startInfo.RedirectStandardError = $true
  if ((Get-FileHash -LiteralPath $bin.FullName -Algorithm SHA256).Hash -ine $ExpectedSha256) {
    throw 'Artifact changed before process launch.'
  }
  $child = [Diagnostics.Process]::Start($startInfo)
  if ($null -eq $child) { throw 'Verified app launch did not return a process.' }
  $stdoutDrain = $child.StandardOutput.BaseStream.CopyToAsync([IO.Stream]::Null)
  $stderrDrain = $child.StandardError.BaseStream.CopyToAsync([IO.Stream]::Null)
  if ($child.SessionId -ne $session -or $child.MainModule.FileName -ine $bin.FullName) {
    throw 'Unexpected child session or executable identity.'
  }
  $clock = [Diagnostics.Stopwatch]::StartNew(); $stable = 0; $lastHandle=[IntPtr]::Zero
  while ($clock.Elapsed.TotalSeconds -lt 30) {
    if ($child.HasExited) { throw 'Application exited before a positively identified visible client.' }
    $obs=Get-Observation $child
    if ($null -ne $obs -and (Test-VisibleClient $obs $child.Id)) {
      if ($lastHandle -eq $obs.Handle) { $stable++ } else { $lastHandle=$obs.Handle; $stable=1 }
      if ($stable -ge 5) { break }
    } else { $stable=0; $lastHandle=[IntPtr]::Zero }
    Start-Sleep -Milliseconds 500
  }
  if ($stable -lt 5) { throw 'No stable, visible, titled nonzero client in interactive session (possible runner/GPU limitation).' }
  $obs=Get-Observation $child
  if ($null -eq $obs -or !(Test-VisibleClient $obs $child.Id) -or $obs.Handle -ne $lastHandle) { throw 'Client identity/visibility changed before close.' }
  Write-Host ('Visible Win32 client confirmed: {0}x{1}; process-owned and stable; no rendered-pixel or route claim.' -f $obs.Width,$obs.Height)
  Confirm-PortableModules $child $false
  if ($mediaMode) {
    $frameClock=[Diagnostics.Stopwatch]::StartNew()
    $lastPhase=0; $changes=0; $verifiedSamples=0
    while ($frameClock.Elapsed.TotalSeconds -lt 40) {
      if ($child.HasExited) { throw 'App exited during local media probe.' }
      Confirm-PortableModules $child $false
      $now=Get-Observation $child
      if ($null -ne $now -and $now.Handle -eq $lastHandle -and (Test-VisibleClient $now $child.Id)) {
        $phase=[NuvioPlaybackPixels]::Phase($now.Handle,[uint32]$child.Id)
        if ($phase -ne 0) {
          Confirm-PortableModules $child $true
          if ($lastPhase -ne 0 -and $phase -ne $lastPhase) { $changes++ }
          $lastPhase=$phase
          $verifiedSamples++
          if ($changes -ge 3) { break }
        }
      }
      Start-Sleep -Milliseconds 250
    }
    if ($changes -lt 3) { throw 'Actual moving video phases unverified in exact foreground client.' }
    Confirm-PortableModules $child $true
    Write-Host ('Packaged synthetic {0} playback: {1} verified samples and {2} red/blue phase changes; no audible-output claim.' -f $launchMode,$verifiedSamples,$changes)
    $obs=Get-Observation $child
    if ($null -eq $obs -or !(Test-VisibleClient $obs $child.Id) -or $obs.Handle -ne $lastHandle) { throw 'Window ownership changed before media close.' }
    Write-Host 'Portable release changing generated video and adjacent libmpv verified.'
  }
  if (!$mediaMode -and $null -ne $inspectFile) {
    # Separate GUI-subsystem inspector, same allowlisted system environment.
    # It examines only the exact live app PID and discards all output bytes.
    if ($child.HasExited -or (Get-FileHash -LiteralPath $inspectFile.FullName -Algorithm SHA256).Hash -ine $InspectorExpectedSha256) {
      throw 'App or inspector identity no longer valid.'
    }
    $inspectStart=[Diagnostics.ProcessStartInfo]::new()
    $inspectStart.FileName=$inspectFile.FullName
    $inspectStart.WorkingDirectory=$inspectFile.DirectoryName
    $inspectStart.UseShellExecute=$false
    $inspectStart.Environment.Clear()
    foreach ($key in $environment.Keys) { $inspectStart.Environment[$key]=$environment[$key] }
    $inspectStart.ArgumentList.Add([string]$child.Id)
    $inspectStart.RedirectStandardOutput=$true; $inspectStart.RedirectStandardError=$true
    $probe=[Diagnostics.Process]::Start($inspectStart)
    if ($null -eq $probe) { throw 'Console inspector launch failed.' }
    try {
      $probeOut=$probe.StandardOutput.BaseStream.CopyToAsync([IO.Stream]::Null)
      $probeErr=$probe.StandardError.BaseStream.CopyToAsync([IO.Stream]::Null)
      if (!$probe.WaitForExit(10000)) { throw 'Console association probe timed out.' }
      if (![Threading.Tasks.Task]::WaitAll([Threading.Tasks.Task[]]@($probeOut,$probeErr),5000)) { throw 'Inspector output did not close.' }
      if ($child.HasExited) { throw 'App exited during console association check.' }
      switch ($probe.ExitCode) {
        0 { Write-Host 'No console associated: AttachConsole returned ERROR_INVALID_HANDLE for exact live app PID.' }
        3 { throw 'The normal GUI application has a console associated.' }
        4 { throw 'Console association inconclusive: ERROR_ACCESS_DENIED.' }
        5 { throw 'Console inspector rejected PID arguments.' }
        6 { throw 'Console association inconclusive: target missing.' }
        default { throw 'Console association check failed or inconclusive.' }
      }
    } finally {
      if (!$probe.HasExited) { $probe.Kill(); $null=$probe.WaitForExit(10000) }
      $probe.Dispose()
    }
    $obs=Get-Observation $child
    if ($null -eq $obs -or !(Test-VisibleClient $obs $child.Id) -or $obs.Handle -ne $lastHandle) { throw 'App client no longer verified after console inspection.' }
  }
  if (!$child.CloseMainWindow()) { throw 'WM_CLOSE request was not accepted.' }
  if (!$child.WaitForExit(20000)) { throw 'Application did not close gracefully.' }
  if ($child.ExitCode -ne 0) { throw ('Application close exit code: {0}' -f $child.ExitCode) }
  if (![Threading.Tasks.Task]::WaitAll([Threading.Tasks.Task[]]@($stdoutDrain,$stderrDrain),5000)) { throw 'Application output streams did not close.' }
  if ($mediaMode) { Write-Host ('Generated {0} local media launch and graceful native window close passed.' -f $launchMode) }
  else { Write-Host 'No-argument launch and graceful native window close passed.' }
  $child.Dispose(); $child=$null
  Assert-VerifiedMedia
  }
  Assert-NoDefaultMpv
  Assert-VerifiedMedia
  Write-Host 'Three isolated portable release probes passed: no-argument, raw AVI, H.264/AAC MP4.' 
} finally {
  try {
    if ($null -ne $child) {
      if (!$child.HasExited) { $child.Kill(); if (!$child.WaitForExit(10000)) { throw 'Failed to terminate own probe process.' } }
      $child.Dispose()
    }
  } finally {
    if ($created) {
      # Remove only the unique rule created by this invocation, and check removal.
      Remove-NetFirewallRule -Name $ruleId -PolicyStore PersistentStore
      if (Get-NetFirewallRule -Name $ruleId -PolicyStore PersistentStore -ErrorAction SilentlyContinue) { throw 'Own rule cleanup failed.' }
    }
  }
}
