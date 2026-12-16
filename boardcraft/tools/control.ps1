param([Parameter(Mandatory=$true)][string]$Method, [string]$ParamsJson = '{}')
$ErrorActionPreference = 'Stop'
$client = [System.Net.Sockets.TcpClient]::new()
try {
    $client.Connect('127.0.0.1', 8791)
    $stream = $client.GetStream()
    $stream.ReadTimeout = 20000
    $reader = [System.IO.StreamReader]::new($stream)
    $writer = [System.IO.StreamWriter]::new($stream)
    $writer.AutoFlush = $true
    $tokenFile = Join-Path (Split-Path $PSScriptRoot -Parent) '.local\control.token'
    $tokenValue = (Get-Content -LiteralPath $tokenFile -Raw).Trim()
    $writer.WriteLine((@{id=1;method='auth';params=@{token=$tokenValue}} | ConvertTo-Json -Compress))
    $authReply = $reader.ReadLine() | ConvertFrom-Json
    if (-not $authReply.ok) { throw 'Local app authentication failed' }
    $writer.WriteLine((@{id=2;method=$Method;params=($ParamsJson | ConvertFrom-Json)} | ConvertTo-Json -Depth 40 -Compress))
    $reply = $reader.ReadLine() | ConvertFrom-Json
    if (-not $reply.ok) { throw $reply.error }
    $reply.result | ConvertTo-Json -Depth 40 -Compress
} finally {
    $client.Dispose()
}
