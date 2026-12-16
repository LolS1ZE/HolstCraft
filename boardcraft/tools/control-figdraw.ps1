param([Parameter(Mandatory=$true)][string]$Method, [string]$ParamsJson = '{}', [int]$Port = 8792)
$ErrorActionPreference = 'Stop'
$client = [System.Net.Sockets.TcpClient]::new()
try {
    $client.Connect('127.0.0.1', $Port)
    $stream = $client.GetStream()
    $stream.ReadTimeout = 30000
    $reader = [System.IO.StreamReader]::new($stream)
    $writer = [System.IO.StreamWriter]::new($stream)
    $writer.AutoFlush = $true
    $tokenFile = Join-Path (Split-Path $PSScriptRoot -Parent) ('.local\figdraw-control\' + $Port + '.token')
    $tokenValue = (Get-Content -LiteralPath $tokenFile -Raw).Trim()
    $writer.WriteLine((@{id=1;token=$tokenValue;method=$Method;params=($ParamsJson | ConvertFrom-Json)} | ConvertTo-Json -Depth 60 -Compress))
    $reply = $reader.ReadLine() | ConvertFrom-Json
    if (-not $reply.ok) { throw $reply.error }
    $reply.result | ConvertTo-Json -Depth 60 -Compress
} finally { $client.Dispose() }
