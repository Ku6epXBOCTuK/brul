$ErrorActionPreference = 'Stop'
$target = (cargo metadata --no-deps --format-version 1 | ConvertFrom-Json).target_directory
$exe = Join-Path $target 'debug/manual_weather.exe'
$raw = Join-Path ([IO.Path]::GetTempPath()) 'manual_weather_gpu.raw'
$log = Join-Path ([IO.Path]::GetTempPath()) 'manual_weather_gpu.log'
Remove-Item $raw, $log -ErrorAction SilentlyContinue

$env:BRUL_EXAMPLE_BACKEND = 'gpu'
$env:BRUL_FRAME_DUMP = $raw
$env:BRUL_LOG_FILE = $log
$env:BRUL_STARTUP_LOG = '1'

$process = Start-Process -FilePath $exe -PassThru
$timer = [Diagnostics.Stopwatch]::StartNew()
while ($timer.Elapsed.TotalSeconds -lt 20 -and -not $process.HasExited) {
    if (Test-Path $raw) {
        $age = (Get-Date) - (Get-Item $raw).LastWriteTime
        if ($age.TotalSeconds -ge 2) { break }
    }
    Start-Sleep -Milliseconds 100
}
if (-not $process.HasExited) {
    $process.CloseMainWindow() | Out-Null
    if (-not $process.WaitForExit(3000)) { Stop-Process -Id $process.Id -Force }
}

Remove-Item Env:BRUL_EXAMPLE_BACKEND
Remove-Item Env:BRUL_FRAME_DUMP
Remove-Item Env:BRUL_LOG_FILE
Remove-Item Env:BRUL_STARTUP_LOG

if (-not (Test-Path $raw)) {
    throw 'no GPU frame dump'
}

Add-Type -AssemblyName System.Drawing
$bytes = [IO.File]::ReadAllBytes($raw)
$bitmap = [Drawing.Bitmap]::new(1180, 880, [Drawing.Imaging.PixelFormat]::Format32bppArgb)
$data = $bitmap.LockBits(
    [Drawing.Rectangle]::new(0, 0, 1180, 880),
    [Drawing.Imaging.ImageLockMode]::WriteOnly,
    [Drawing.Imaging.PixelFormat]::Format32bppArgb
)
[Runtime.InteropServices.Marshal]::Copy($bytes, 0, $data.Scan0, $bytes.Length)
$bitmap.UnlockBits($data)
$output = Join-Path $PSScriptRoot '../fixtures/weather.png'
$bitmap.Save($output, [Drawing.Imaging.ImageFormat]::Png)
$bitmap.Dispose()
Write-Output $output
