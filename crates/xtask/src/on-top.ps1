# SPDX-License-Identifier: Apache-2.0
# Keeps the window of one process above all others for some seconds, puts away what covers it, and
# fails if something still does at the end.
param([int]$Id, [int]$Seconds)
$ErrorActionPreference = 'Stop'
$user = Add-Type -Name User -Namespace Demo -PassThru -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int width, int height, uint flags);
[DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(long point);
[DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr window, uint kind);
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window, int how);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
'@
Add-Type -AssemblyName System.Windows.Forms
$area = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea

# The first window of another program that covers the app, or 0.
function Get-Cover {
    foreach ($column in 1..5) {
        foreach ($row in 1..5) {
            $x = [long]($area.X + $column * $area.Width / 6)
            $y = [long]($area.Y + $row * $area.Height / 6)
            $found = $user::GetAncestor($user::WindowFromPoint($x -bor ($y -shl 32)), 2)
            $owner = [uint32]0
            [void]$user::GetWindowThreadProcessId($found, [ref]$owner)
            if ($owner -ne $Id) { return $found }
        }
    }
    return [IntPtr]::Zero
}

$app = Get-Process -Id $Id
for ($i = 0; $i -lt 150 -and $app.MainWindowHandle -eq 0; $i++) {
    Start-Sleep -Milliseconds 100
    $app.Refresh()
}
$end = (Get-Date).AddSeconds($Seconds)
do {
    # The first window of the app may not be the one that stays.
    $app.Refresh()
    $window = $app.MainWindowHandle
    # Topmost, with the same place and size.
    if (-not $user::SetWindowPos($window, [IntPtr](-1), 0, 0, 0, 0, 3)) { throw 'the app has no window' }
    Start-Sleep -Milliseconds 200
    $cover = Get-Cover
    if ($cover -ne [IntPtr]::Zero) {
        $owner = [uint32]0
        [void]$user::GetWindowThreadProcessId($cover, [ref]$owner)
        $name = (Get-Process -Id $owner -ErrorAction SilentlyContinue).ProcessName
        Write-Host "$(Get-Date -Format T) puts away a window of $name"
        # The Start menu cannot be hidden. Windows starts it again, closed.
        if ($name -eq 'StartMenuExperienceHost') { Stop-Process -Id $owner -Force -ErrorAction SilentlyContinue }
        else { [void]$user::ShowWindow($cover, 0) }
    }
} while ((Get-Date) -lt $end)
if ((Get-Cover) -ne [IntPtr]::Zero) { throw 'another window covers the app' }
