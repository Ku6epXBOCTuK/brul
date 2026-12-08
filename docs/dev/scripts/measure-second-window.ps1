param(
    [ValidateRange(1, 20)][int]$Runs = 5,
    [ValidateRange(1, 30)][int]$TimeoutSeconds = 10
)

$ErrorActionPreference = 'Stop'

$target = (cargo metadata --no-deps --format-version 1 | ConvertFrom-Json).target_directory
$binary = Join-Path $target 'release\examples\two_windows.exe'
cargo build -p brul-window --example two_windows --release

$env:BRUL_STARTUP_LOG = '1'
$folder = Join-Path $env:TEMP 'brul-two-windows'
New-Item -ItemType Directory -Force -Path $folder | Out-Null
$stdout = Join-Path $folder 'stdout.log'
$stderr = Join-Path $folder 'stderr.log'

function Get-Values([string]$text, [string]$pattern) {
    @([regex]::Matches($text, $pattern) | ForEach-Object {
        [double]::Parse($_.Groups[1].Value, [cultureinfo]::InvariantCulture)
    })
}

function Get-Median([double[]]$Values) {
    $sorted = @($Values | Sort-Object)
    $middle = [int]($sorted.Count / 2)
    if ($sorted.Count % 2 -eq 0) {
        return ($sorted[$middle - 1] + $sorted[$middle]) / 2
    }
    return $sorted[$middle]
}

$instances = @()
$adapters = @()
$devices = @()
$first = @()
$second = @()
$created = @()

for ($run = 0; $run -lt $Runs; $run++) {
    $process = Start-Process -FilePath $binary -RedirectStandardOutput $stdout `
        -RedirectStandardError $stderr -PassThru
    if (-not $process.WaitForExit($TimeoutSeconds * 1000)) {
        Stop-Process -Id $process.Id -Force
        $process.WaitForExit()
    }
    $text = (Get-Content $stdout -Raw) + (Get-Content $stderr -Raw)

    $instances += @(Get-Values $text 'brul gpu instance: ([0-9]+(?:\.[0-9]+)?) ms')
    $adapters += @(Get-Values $text 'brul gpu device #[0-9]+: adapter ([0-9]+(?:\.[0-9]+)?) ms')
    $devices += @(Get-Values $text 'device ([0-9]+(?:\.[0-9]+)?) ms')
    $configure = @(Get-Values $text 'brul gpu window #[0-9]+: configure ([0-9]+(?:\.[0-9]+)?) ms')
    $created += @([regex]::Matches($text, 'brul gpu device #').Count)
    if ($configure.Count -ge 2) {
        $first += $configure[0]
        $second += $configure[1]
    }
}

function Show-Line([string]$name, [double[]]$values, [string]$unit) {
    if ($values.Count -eq 0) {
        Write-Output "$name : no samples"
        return
    }
    Write-Output ("{0} ({1}/{2}): median {3} {4}" -f `
        $name, $values.Count, $Runs, `
        (Get-Median $values).ToString('F1', [cultureinfo]::InvariantCulture), $unit)
}

Show-Line 'device creations' $created ''
Show-Line 'gpu instance' $instances 'ms'
Show-Line 'request_adapter' $adapters 'ms'
Show-Line 'request_device' $devices 'ms'
Show-Line 'first window configure' $first 'ms'
Show-Line 'second window configure' $second 'ms'
