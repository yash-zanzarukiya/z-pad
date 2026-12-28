param(
    [Parameter(Mandatory=$true)][string[]]$Commands,
    [string]$PipePath = "C:\tmp\zpad-driver.sock",
    [int]$TimeoutMs = 15000
)

$ErrorActionPreference = "Stop"
$pipeName = $PipePath.Replace("\", "/")
$winPipe = "\\.\pipe\$pipeName"

$client = $null
$sw = [System.Diagnostics.Stopwatch]::StartNew()
while ($sw.ElapsedMilliseconds -lt $TimeoutMs) {
    try {
        $fs = [System.IO.Pipes.NamedPipeClientStream]::new(".", $pipeName, [System.IO.Pipes.PipeDirection]::InOut)
        $fs.Connect(500)
        $client = $fs
        break
    } catch {
        Start-Sleep -Milliseconds 150
    }
}

if (-not $client) {
    throw "Failed to connect to driver pipe $winPipe within ${TimeoutMs}ms"
}

try {
    $utf8NoBom = [System.Text.UTF8Encoding]::new($false)
    $writer = [System.IO.StreamWriter]::new($client, $utf8NoBom, 4096, $true)
    $writer.AutoFlush = $true
    $reader = [System.IO.StreamReader]::new($client, $utf8NoBom, $false, 4096, $true)

    foreach ($cmd in $Commands) {
        $writer.WriteLine($cmd)
        $reply = $reader.ReadLine()
        Write-Output ">> $cmd"
        Write-Output "<< $reply"
    }
} finally {
    if ($writer) { $writer.Dispose() }
    if ($reader) { $reader.Dispose() }
    $client.Dispose()
}
