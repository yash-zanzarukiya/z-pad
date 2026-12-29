param(
    [Parameter(Mandatory = $true, Position = 0)]
    [string]$Action,
    [Parameter(Position = 1, ValueFromRemainingArguments = $true)]
    [string[]]$Rest,
    [string]$File = "",
    [string]$Size = "1160x740",
    [int]$Frames = 3,
    [string]$Exe = "D:\yashpz\GPUI\z-pad\target\debug\z-pad.exe",
    [string]$PipePath = "C:\tmp\zpad-driver.sock",
    [int]$TimeoutMs = 15000
)

$ErrorActionPreference = "Stop"

function Invoke-Driver {
    param([string[]]$Commands, [int]$ConnectTimeoutMs = $TimeoutMs)

    $pipeName = $PipePath.Replace("\", "/")
    $client = $null
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt $ConnectTimeoutMs) {
        try {
            $fs = [System.IO.Pipes.NamedPipeClientStream]::new(
                ".",
                $pipeName,
                [System.IO.Pipes.PipeDirection]::InOut
            )
            $fs.Connect(300)
            $client = $fs
            break
        } catch {
            Start-Sleep -Milliseconds 120
        }
    }

    if (-not $client) {
        throw "No running driver pipe at \\.\pipe\$pipeName (run: zpad.ps1 start)"
    }

    $utf8NoBom = [System.Text.UTF8Encoding]::new($false)
    $writer = $null
    $reader = $null
    try {
        $writer = [System.IO.StreamWriter]::new($client, $utf8NoBom, 4096, $true)
        $writer.AutoFlush = $true
        $reader = [System.IO.StreamReader]::new($client, $utf8NoBom, $false, 4096, $true)
        foreach ($line in $Commands) {
            $writer.WriteLine($line)
            $reply = $reader.ReadLine()
            Write-Output $reply
            if ($reply -and $reply.Contains('"ok":false')) {
                $script:hadDriverError = $true
            }
        }
    } finally {
        if ($writer) { $writer.Dispose() }
        if ($reader) { $reader.Dispose() }
        $client.Dispose()
    }
}

function Start-ZPadSession {
    $existing = Get-Process -Name "z-pad" -ErrorAction SilentlyContinue
    if ($existing) {
        throw "z-pad is already running (PID $($existing.Id -join ', ')). Run 'zpad.ps1 stop' first."
    }
    if (-not (Test-Path $Exe)) {
        throw "Binary not found: $Exe (run: cargo build -p zpad-app --features driver)"
    }

    $env:GPUI_KIT_DRIVER = "socket:$PipePath"
    $env:GPUI_KIT_DRIVER_SIZE = $Size
    $startArgs = @{
        FilePath = $Exe
        PassThru = $true
    }
    if ($File) {
        $resolved = (Resolve-Path $File).Path
        $startArgs.ArgumentList = @($resolved)
    }

    $proc = Start-Process @startArgs
    try {
        $reply = Invoke-Driver -Commands @("windows") -ConnectTimeoutMs $TimeoutMs
        Write-Output "PID=$($proc.Id) $reply"
    } catch {
        if (-not $proc.HasExited) {
            Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
        }
        throw
    }
}

function Stop-ZPadSession {
    $existing = Get-Process -Name "z-pad" -ErrorAction SilentlyContinue
    if (-not $existing) {
        Write-Output '{"ok":true,"status":"not_running"}'
        return
    }
    try {
        Invoke-Driver -Commands @("quit") -ConnectTimeoutMs 2000 | Out-Null
    } catch {
        # Pipe already closed or non-driver instance running.
    }
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt 2500) {
        if (-not (Get-Process -Name "z-pad" -ErrorAction SilentlyContinue)) {
            Write-Output '{"ok":true,"status":"stopped"}'
            return
        }
        Start-Sleep -Milliseconds 100
    }
    Get-Process -Name "z-pad" -ErrorAction SilentlyContinue | Stop-Process -Force
    Write-Output '{"ok":true,"status":"force_stopped"}'
}

$script:hadDriverError = $false

switch ($Action.ToLowerInvariant()) {
    "serve" {
        $existing = Get-Process -Name "z-pad" -ErrorAction SilentlyContinue
        if ($existing) {
            throw "z-pad is already running (PID $($existing.Id -join ', ')). Run 'zpad.ps1 stop' first."
        }
        if (-not (Test-Path $Exe)) {
            throw "Binary not found: $Exe (run: cargo build -p zpad-app --features driver)"
        }
        $env:GPUI_KIT_DRIVER = "socket:$PipePath"
        $env:GPUI_KIT_DRIVER_SIZE = $Size
        if ($File) {
            $resolved = (Resolve-Path $File).Path
            & $Exe $resolved
        } else {
            & $Exe
        }
    }
    "start" {
        Start-ZPadSession
    }
    "stop" {
        Stop-ZPadSession
    }
    "restart" {
        Stop-ZPadSession
        Start-ZPadSession
    }
    "status" {
        $existing = Get-Process -Name "z-pad" -ErrorAction SilentlyContinue
        if (-not $existing) {
            Write-Output '{"ok":true,"running":false}'
            exit 0
        }
        $reply = Invoke-Driver -Commands @("windows") -ConnectTimeoutMs 2000
        Write-Output "PID=$($existing.Id -join ',') $reply"
    }
    "shot" {
        if (-not $Rest -or $Rest.Count -lt 1) {
            throw "Usage: zpad.ps1 shot <path.png> [-Frames 3]"
        }
        $target = [System.IO.Path]::GetFullPath($Rest[0])
        $parent = Split-Path -Parent $target
        if ($parent -and -not (Test-Path $parent)) {
            New-Item -ItemType Directory -Path $parent -Force | Out-Null
        }
        $replies = @(Invoke-Driver -Commands @("frame $Frames", "screenshot $target"))
        Write-Output $replies[-1]
    }
    "batch" {
        if (-not $Rest -or $Rest.Count -lt 1) {
            throw "Usage: zpad.ps1 batch '<cmd1>' '<cmd2>' ..."
        }
        Invoke-Driver -Commands $Rest
    }
    "cmd" {
        if (-not $Rest -or $Rest.Count -lt 1) {
            throw "Usage: zpad.ps1 cmd '<driver command>'"
        }
        Invoke-Driver -Commands @(($Rest -join " "))
    }
    default {
        # Direct pass-through: e.g. zpad.ps1 click id:tb-theme | zpad.ps1 key ctrl-k
        $line = (@($Action) + $Rest) -join " "
        Invoke-Driver -Commands @($line)
    }
}

if ($script:hadDriverError) {
    exit 1
}
