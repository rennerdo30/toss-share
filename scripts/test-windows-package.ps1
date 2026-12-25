# Tests a Windows build the way a user gets it: complete, one instance only,
# and able to quit. Usage: test-windows-package.ps1 <folder with toss.exe>
param([Parameter(Mandatory)][string]$Folder)
$ErrorActionPreference = 'Stop'

$StartSeconds = 60
$ExitMilliseconds = 30000
$SettleSeconds = 5
$WM_QUIT = 0x12

Add-Type -Namespace Toss -Name Native -MemberDefinition @'
[DllImport("user32.dll", SetLastError = true)]
public static extern bool PostThreadMessage(uint thread, uint message, UIntPtr wparam, IntPtr lparam);
[DllImport("user32.dll")]
public static extern uint GetWindowThreadProcessId(IntPtr window, IntPtr process);
'@

function Start-Toss {
    $process = Start-Process $exe -PassThru
    # Without this, the exit code is lost when the process ends.
    $null = $process.Handle
    $process
}

foreach ($file in 'toss.exe', 'rust_lib_toss.dll', 'vcruntime140.dll', 'vcruntime140_1.dll', 'msvcp140.dll') {
    if (-not (Test-Path (Join-Path $Folder $file))) { throw "$file is missing" }
}
$exe = (Resolve-Path (Join-Path $Folder 'toss.exe')).Path

$first = Start-Toss
try {
    $deadline = (Get-Date).AddSeconds($StartSeconds)
    while ($first.MainWindowHandle -eq [IntPtr]::Zero) {
        if ($first.HasExited) { throw "Toss exited with code $($first.ExitCode)" }
        if ((Get-Date) -gt $deadline) { throw 'Toss shows no window' }
        Start-Sleep -Milliseconds 200
        $first.Refresh()
    }
    Start-Sleep -Seconds $SettleSeconds

    $second = Start-Toss
    if (-not $second.WaitForExit($ExitMilliseconds)) {
        $second.Kill()
        throw 'A second instance keeps running'
    }
    if ($second.ExitCode -ne 0) { throw "The second instance exited with code $($second.ExitCode)" }
    if ($first.HasExited) { throw 'The second instance ended the first one' }

    # Ends the message loop like "Quit Toss" does.
    $thread = [Toss.Native]::GetWindowThreadProcessId($first.MainWindowHandle, [IntPtr]::Zero)
    if (-not [Toss.Native]::PostThreadMessage($thread, $WM_QUIT, [UIntPtr]::Zero, [IntPtr]::Zero)) {
        throw 'Cannot ask Toss to quit'
    }
    if (-not $first.WaitForExit($ExitMilliseconds)) { throw 'Toss does not quit' }
    if ($first.ExitCode -ne 0) { throw ('Toss crashed while quitting: 0x{0:X8}' -f $first.ExitCode) }
} finally {
    if (-not $first.HasExited) { $first.Kill() }
}
Write-Output 'Passed: complete, one instance, quits cleanly'
