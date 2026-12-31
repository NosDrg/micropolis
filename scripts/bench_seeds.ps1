param(
    [int[]]$Seeds = @(1, 7, 42, 99, 123, 2026),
    [int]$Width = 32,
    [int]$Height = 32,
    [int]$Ticks = 300,
    [string]$CsvOut = ""
)

$ErrorActionPreference = "Stop"

# 1. Build bản release một lần để chạy nhanh
Write-Host "Building sim-cli (release)..." -ForegroundColor Cyan
cargo build --release --bin sim-cli | Out-Null
$binPath = ".\target\release\sim-cli.exe"
if (-not (Test-Path $binPath)) {
    throw "Không tìm thấy binary tại $binPath"
}

# 2. Chuỗi lệnh NDJSON mẫu (chỉnh lại tên variant nếu Command JSON của bạn khác)
$commands = @(
    '{"SetTaxRate":{"rate":7}}'
    "{`"Step`":{`"ticks`":$Ticks}}"
) -join "`n"

$results = @()

foreach ($seed in $Seeds) {
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $output = $commands | & $binPath --width $Width --height $Height --seed $seed --terrain 2>&1
    $exitCode = $LASTEXITCODE
    $sw.Stop()

    if ($exitCode -ne 0) {
        $results += [PSCustomObject]@{
            Seed      = $seed
            Status    = "FAIL($exitCode)"
            Tick      = "-"
            Funds     = "-"
            Happiness = "-"
            Season    = "-"
            Temp      = "-"
            Flooded   = "-"
            Burning   = "-"
            Ms        = $sw.ElapsedMilliseconds
        }
        Write-Warning "Seed $seed lỗi: $output"
        continue
    }

    # Lấy dòng JSON cuối cùng (CitySummary cuối kỳ)
    $lastLine = ($output | Where-Object { $_ -match '^\{.*\}$' } | Select-Object -Last 1)
    $summary = $lastLine | ConvertFrom-Json

    $results += [PSCustomObject]@{
        Seed      = $seed
        Status    = "OK"
        Tick      = $summary.tick
        Funds     = $summary.funds
        Happiness = $summary.happiness
        Season    = $summary.season
        Temp      = $summary.temperature
        Flooded   = $summary.flooded_tiles
        Burning   = $summary.burning_tiles
        Ms        = $sw.ElapsedMilliseconds
    }
}

# 3. In bảng so sánh
$results | Format-Table -AutoSize

# 4. Xuất CSV nếu có truyền -CsvOut
if ($CsvOut -ne "") {
    $results | Export-Csv -Path $CsvOut -NoTypeInformation -Encoding UTF8
    Write-Host "Results exported to $CsvOut" -ForegroundColor Green
}