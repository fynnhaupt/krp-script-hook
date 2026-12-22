<#
.SYNOPSIS
Runs Kart Racing Pro without a player, through the probe plugin.

.EXAMPLE
crates\probe\probe.ps1 start
crates\probe\probe.ps1 send 'steer 0' 'throttle 0' 'start'
crates\probe\probe.ps1 send 'throttle 1' 'watch 500'
crates\probe\probe.ps1 stop

.EXAMPLE
crates\probe\probe.ps1 track
crates\probe\probe.ps1 start -Track krptest
crates\probe\probe.ps1 send 'steer 0' 'throttle 0' 'start'
crates\probe\probe.ps1 lap

.EXAMPLE
crates\probe\probe.ps1 start -Name a
crates\probe\probe.ps1 start -Name b -Kart b_kz1
crates\probe\probe.ps1 send -Name b 'state'
crates\probe\probe.ps1 stop -Name a
crates\probe\probe.ps1 stop -Name b

.DESCRIPTION
start   Builds and installs the probe, starts a test session and waits for the pit.
        -Kart and -Track pick the kart and the track. -Minimized keeps the window out
        of the way and leaves the focus where it is; no screenshots then.
        -Settings sets what docs\research\launch.md lists under [settings], such as temperature=30,
        and with a section in front any other key, such as kart.paint=red.
        -Join <address> joins a server instead of starting a test session; -Kart and -Track have no
        effect then. A second game on one PC needs a port of its own:
        -Join '127.0.0.1:54410 -clientport 54511'.
        -Timeout is how many seconds the game may take to the pit.
        -Scripts builds and installs the hook too, with these scripts: examples of the crates hook
        and sdk, by name, such as -Scripts hello,test_script. The last stop removes them again.
send    Sends commands (see src\command.rs) and prints what the probe logged since the last call.
stop    Closes the game, and removes the probe with the last one.
track   Builds the test track with Blender and installs it into the game's mods folder, as three
        tracks that differ in where the kart starts: krptest on the loop's straight, krptest_pads
        in front of the row of surfaces, krptest_ramp in front of the ramp.
lap     Drives around krptest for -Seconds at -Speed (m/s), once the kart is on track. Needs Python.

-Name runs several games at once. Each has a folder (krpprobe-<name>) and a profile
(krptest-<name>) of its own; without it they are krpprobe and krptest. Starts and stops wait for
each other. The games share the installed probe, so changing it means stopping them all.
#>
param(
    [Parameter(Mandatory, Position = 0)][ValidateSet('start', 'send', 'stop', 'track', 'lap')][string]$Action,
    [Parameter(Position = 1, ValueFromRemainingArguments)][string[]]$Commands,
    [ValidatePattern('^[a-zA-Z0-9]*$')][string]$Name = '',
    [string]$Kart = 'c_kf1',
    [string]$Track = 'essay',
    [switch]$Minimized,
    [string[]]$Settings = @(),
    [string]$Join = '',
    [string[]]$Scripts = @(),
    [int]$Timeout = 90,
    [int]$Seconds = 75,
    [int]$Speed = 11
)

$ErrorActionPreference = 'Stop'
$appId = 415600
$suffix = if ($Name) { "-$Name" } else { '' }
$testProfile = "krptest$suffix"

$steam = (Get-ItemProperty 'HKCU:\Software\Valve\Steam').SteamExe
$libraries = Select-String -Path "$(Split-Path $steam)\steamapps\libraryfolders.vdf" -Pattern '"path"\s+"(.+)"' |
    ForEach-Object { $_.Matches[0].Groups[1].Value -replace '\\\\', '\' }
$library = $libraries | Where-Object { Test-Path "$_\steamapps\appmanifest_$appId.acf" } | Select-Object -First 1
if (-not $library) { throw 'Kart Racing Pro is not installed in any Steam library.' }
$game = "$library\steamapps\common\Kart Racing Pro"
$plugin = "$game\plugins\krpprobe.dlo"
$parameters = "$game\krpprobe$suffix.ini"

$userData = "$([Environment]::GetFolderPath('MyDocuments'))\PiBoSo\Kart Racing Pro"
$folder = "$userData\krpprobe$suffix"
$log = "$folder\log.txt"
$position = "$folder\position.txt"
$processFile = "$folder\process.txt"
$hook = "$game\plugins\krp_script_hook.dlo"
$installed = "$userData\krpprobe-installed.txt"

# The running game that `start` noted in this file. Windows reuses process ids, hence the start time
function Get-Game([string]$File = $processFile) {
    if (-not (Test-Path $File)) { return }
    $id, $started = Get-Content $File
    Get-Process -Id $id -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -eq 'kart' -and $_.StartTime.Ticks -eq $started }
}

function Test-AnyGame { [bool](Get-Item "$userData\krpprobe*\process.txt" | Where-Object { Get-Game $_.FullName }) }

function Start-Steam {
    $active = 'HKCU:\Software\Valve\Steam\ActiveProcess'
    $ready = { (Get-Process steam -ErrorAction SilentlyContinue) -and (Get-ItemProperty $active).ActiveUser }
    if (& $ready) { return }
    Start-Process $steam '-silent'
    if (-not (Wait-Until $ready 60)) { throw 'Steam did not log in.' }
}

# Steam starts a game only once, so this starts it directly. With SteamAppId set, the game does
# not hand itself back to Steam; it still needs Steam to run.
function Start-Game {
    $file = Split-Path $parameters -Leaf
    $mode = if ($Join) { "-directconnect $Join" } else { '-testing' }
    # Unlike Start-Process, this can open a window minimized without giving it the focus
    $shell = New-Object -ComObject WScript.Shell
    $shell.CurrentDirectory = $game
    $style = if ($Minimized) { 7 } else { 1 }
    $before = $env:SteamAppId
    $env:SteamAppId = $appId
    try { $shell.Run("`"$game\kart.exe`" $mode -set profile $testProfile -set params $file", $style, $false) | Out-Null }
    finally { $env:SteamAppId = $before }
    $find = { Get-CimInstance Win32_Process -Filter "Name = 'kart.exe'" | Where-Object { $_.CommandLine -like "* $file*" } }
    if (-not (Wait-Until $find 5)) { throw 'The game did not start.' }
    $process = Get-Process -Id (& $find).ProcessId
    Set-Content $processFile $process.Id, $process.StartTime.Ticks
}

# A running game keeps the plugin's file open
function Install-Probe([string]$Dll) {
    if ((Test-Path $plugin) -and (Get-FileHash $plugin).Hash -eq (Get-FileHash $Dll).Hash) { return }
    if (Test-AnyGame) { throw 'The probe has changed. Stop the other games first.' }
    Copy-Item $Dll $plugin
}

# The hook and its scripts, noted in a file so that the last stop removes only what this put there
function Install-Hook([string]$Root) {
    $built = "$Root\target\release"
    cargo build --release --quiet --manifest-path "$Root\Cargo.toml" -p krp-script-hook -p krp-script-hook-sdk --lib --examples
    if ($LASTEXITCODE) { throw 'The build of the hook failed.' }
    $mine = if (Test-Path $installed) { @(Get-Content $installed) } else { @() }
    $files = [ordered]@{ $hook = "$built\krp_script_hook.dll" }
    foreach ($script in $Scripts) { $files["$game\scripts\$script\$script.dll"] = "$built\examples\$script.dll" }
    foreach ($target in $files.Keys) {
        if ((Test-Path $target) -and $target -notin $mine) { throw "$target is not from the probe. Move it away first." }
        New-Item -ItemType Directory -Force (Split-Path $target) | Out-Null
        if ($target -notin $mine) { Add-Content $installed $target }
        if ((Test-Path $target) -and (Get-FileHash $target).Hash -eq (Get-FileHash $files[$target]).Hash) { continue }
        # A running game keeps the hook's file open, but not the scripts'
        if ($target -eq $hook -and (Test-Path $target) -and (Test-AnyGame)) { throw 'The hook has changed. Stop the other games first.' }
        Copy-Item $files[$target] $target -Force
    }
}

function Remove-Hook {
    if (-not (Test-Path $installed)) { return }
    foreach ($target in Get-Content $installed) {
        Remove-Item $target -ErrorAction SilentlyContinue
        foreach ($empty in (Split-Path $target), "$game\scripts") {
            if ($empty -like "$game\scripts*" -and (Test-Path $empty) -and -not (Get-ChildItem $empty)) { Remove-Item $empty }
        }
    }
    Remove-Item $installed
}

# The game reads the first section of a name only, so keys are gathered by section
function Get-Parameters {
    $sections = [ordered]@{ kart = @("kart_id=$Kart"); track = @("track_id=$Track"); settings = @() }
    foreach ($setting in $Settings) {
        $section, $key = if ($setting -match '^(\w+)\.(\w+=.*)$') { $Matches[1], $Matches[2] } else { 'settings', $setting }
        $sections[$section] = @($sections[$section]) + $key
    }
    foreach ($section in $sections.Keys) { "[$section]"; $sections[$section]; '' }
}

function Read-Log { if (Test-Path $log) { @(Get-Content $log) } else { @() } }

# Prints the log lines that no earlier call has printed
function Show-Log {
    $lines = @(Read-Log)
    $seen = if (Test-Path $position) { [int](Get-Content $position) } else { 0 }
    $lines | Select-Object -Skip $seen
    Set-Content $position $lines.Count
}

function Wait-Until([scriptblock]$Condition, [int]$Seconds) {
    $watch = [Diagnostics.Stopwatch]::StartNew()
    while ($watch.Elapsed.TotalSeconds -lt $Seconds) {
        if (& $Condition) { return $true }
        Start-Sleep -Milliseconds 100
    }
    $false
}

# A profile of its own keeps the tests out of the player's settings and records
function New-TestProfile {
    $target = "$userData\profiles\$testProfile"
    if (Test-Path "$target\profile.ini") { return }
    $last = Select-String -Path "$userData\global.ini" -Pattern '^lastprofile=(.+)$'
    $source = $last.Matches[0].Groups[1].Value.Trim()
    Copy-Item "$userData\profiles\$source" $target -Recurse
    $ansi = [Text.Encoding]::Default
    $ini = [IO.File]::ReadAllText("$target\profile.ini", $ansi)
    $values = @{ name = $testProfile; x = 1280; y = 720; fullscreen = 0; master_volume = 0 }
    foreach ($key in $values.Keys) { $ini = $ini -replace "(?m)^$key=[^\r\n]*", "$key=$($values[$key])" }
    [IO.File]::WriteAllText("$target\profile.ini", $ini, $ansi)
    Copy-Item "$target\profile.ini" "$target\profile.ini.bak" -Force
}

function Remove-Probe {
    Remove-Item $parameters, $processFile -ErrorAction SilentlyContinue
    if (-not (Test-AnyGame)) {
        Remove-Item $plugin -ErrorAction SilentlyContinue
        Remove-Hook
    }
}

# Two starts at once would both build and install the probe, and a stop could remove it in between
$turn = New-Object Threading.Mutex $false, 'krpprobe'
$waits = $Action -in 'start', 'stop'
if ($waits) {
    try { if (-not $turn.WaitOne(300000)) { throw 'Another start or stop did not finish.' } }
    catch [Threading.AbandonedMutexException] { }
}
try {
    switch ($Action) {
        'start' {
            if (Get-Game) { throw 'This game is already running. Use -Name to start another one.' }
            $root = Resolve-Path "$PSScriptRoot\..\.."
            cargo build --release --quiet --manifest-path "$root\Cargo.toml" -p krp-script-hook-probe
            if ($LASTEXITCODE) { throw 'The build failed.' }
            New-TestProfile
            New-Item -ItemType Directory -Force $folder | Out-Null
            Remove-Item $log, $position, "$folder\commands.txt" -ErrorAction SilentlyContinue
            Install-Probe "$root\target\release\krp_script_hook_probe.dll"
            if ($Scripts) { Install-Hook $root }
            Set-Content $parameters (Get-Parameters) -Encoding Ascii
            Start-Steam
            Start-Game
            $inPit = Wait-Until { (Read-Log) -match 'SCREEN pit/' -or -not (Get-Game) } $Timeout
            $inPit = $inPit -and (Get-Game)
            Show-Log
            if (-not $inPit) {
                if (-not (Get-Game)) { Remove-Probe }
                throw 'The game did not reach the pit. If it closed at once, check the kart and track ids.'
            }
        }
        'send' {
            if (-not (Get-Game)) { throw 'The game is not running.' }
            $waiting = ($Commands -match '^wait \d+$' -replace '\D' | Measure-Object -Sum).Sum
            $done = @((Read-Log) -match ' DONE$').Count
            # Renamed into place, so the probe never reads half a file
            [IO.File]::WriteAllLines("$folder\commands.tmp", $Commands)
            Move-Item "$folder\commands.tmp" "$folder\commands.txt" -Force
            $answered = Wait-Until { @((Read-Log) -match ' DONE$').Count -gt $done -or -not (Get-Game) } (15 + $waiting / 1000)
            Show-Log
            if (-not $answered) { throw 'The probe did not answer.' }
        }
        'track' {
            $blender = Get-ChildItem "$env:ProgramFiles\Blender Foundation\*\blender.exe" |
                Sort-Object { [version]($_.Directory.Name -replace '[^\d.]') } | Select-Object -Last 1
            if (-not $blender) { throw 'Blender is not installed.' }
            $out = "$(Resolve-Path "$PSScriptRoot\..\..")\target\track"
            $output = & $blender.FullName --background --factory-startup --python-exit-code 1 --python "$PSScriptRoot\track\build_track.py" -- $out
            if ($LASTEXITCODE) { $output; throw 'The track could not be built.' }
            $tracks = "$userData\mods\tracks"
            New-Item -ItemType Directory -Force $tracks | Out-Null
            Get-ChildItem $out -Directory -Filter 'krptest*' | ForEach-Object {
                Copy-Item $_.FullName $tracks -Recurse -Force
                "$tracks\$($_.Name)"
            }
        }
        'lap' {
            if (-not (Get-Game)) { throw 'The game is not running.' }
            python "$PSScriptRoot\track\pilot.py" $folder $Seconds $Speed
            if ($LASTEXITCODE) { throw 'The driver failed.' }
        }
        'stop' {
            $process = Get-Game
            if ($process) {
                $process.CloseMainWindow() | Out-Null
                if (-not $process.WaitForExit(15000)) { throw 'The game did not close.' }
            }
            Show-Log
            Remove-Probe
        }
    }
}
finally { if ($waits) { $turn.ReleaseMutex() } }
