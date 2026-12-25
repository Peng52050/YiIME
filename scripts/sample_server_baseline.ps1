param(
    [switch]$DryRun,
    [int]$Samples = 5,
    [int]$IntervalMs = 1000,
    [string]$Tier = "zero-neural",
    [string]$OutJson = ""
)

$ErrorActionPreference = "Stop"

$tiers = @(
    @{ Id = "zero-neural"; Label = "零神经档 (0 MB)"; TargetWsMB = 35 },
    @{ Id = "micro-4m"; Label = "微擎 4M (4.5 MB INT8)"; TargetWsMB = 55 },
    @{ Id = "light-40m"; Label = "知意轻量 / 含章通变 (~43 MB)"; TargetWsMB = 180 },
    @{ Id = "balanced-175m"; Label = "知意均衡 (~175 MB)"; TargetWsMB = 420 }
)

if ($DryRun) {
    Write-Output "=== YiIMEServer 4-Tier Resource Baseline Schema (DryRun) ==="
    Write-Output "| Tier ID | Label | Target WorkingSet (MB) | Sampled WS (MB) | Private (MB) | Handles | Threads |"
    Write-Output "| :--- | :--- | ---: | ---: | ---: | ---: | ---: |"
    foreach ($t in $tiers) {
        Write-Output ("| ``{0}`` | {1} | <= {2} | - | - | - | - |" -f $t.Id, $t.Label, $t.TargetWsMB)
    }
    exit 0
}

$records = @()
$firstCpu = $null
for ($i = 1; $i -le $Samples; $i++) {
    $proc = Get-Process -Name "YiIMEServer" -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $proc) {
        Write-Error "YiIMEServer process not found. Run with -DryRun to validate schema only."
        exit 1
    }
    $exePath = $null
    $exeSha = $null
    try {
        $exePath = $proc.Path
        if ($exePath -and (Test-Path $exePath)) {
            $exeSha = (Get-FileHash -Path $exePath -Algorithm SHA256).Hash
        }
    } catch {}
    $cpuSec = [Math]::Round($proc.CPU, 3)
    if ($null -eq $firstCpu) { $firstCpu = $cpuSec }
    $mappedAssets = @()
    try {
        foreach ($mod in $proc.Modules) {
            if ($mod.FileName -match '\.(yi|yim|qj|qjm|safetensors)$') {
                $mappedAssets += $mod.FileName
            }
        }
    } catch {}
    $records += [PSCustomObject]@{
        sample        = $i
        timestamp     = (Get-Date).ToString("o")
        tier          = $Tier
        pid           = $proc.Id
        exe_path      = $exePath
        exe_sha256    = $exeSha
        ws_mb         = [Math]::Round($proc.WorkingSet64 / 1MB, 2)
        peak_ws_mb    = [Math]::Round($proc.PeakWorkingSet64 / 1MB, 2)
        priv_mb       = [Math]::Round($proc.PrivateMemorySize64 / 1MB, 2)
        cpu_sec       = $cpuSec
        cpu_delta_s   = [Math]::Round($cpuSec - $firstCpu, 3)
        handles       = $proc.HandleCount
        threads       = $proc.Threads.Count
        mapped_assets = $mappedAssets
    }
    if ($i -lt $Samples) {
        Start-Sleep -Milliseconds $IntervalMs
    }
}

$elapsedSec = [Math]::Max(0.001, ($Samples - 1) * ($IntervalMs / 1000.0))
$summary = [PSCustomObject]@{
    tier         = $Tier
    sample_count = $records.Count
    pid          = $records[0].pid
    exe_path     = $records[0].exe_path
    exe_sha256   = $records[0].exe_sha256
    avg_ws_mb    = [Math]::Round(($records | Measure-Object -Property ws_mb -Average).Average, 2)
    max_ws_mb    = ($records | Measure-Object -Property ws_mb -Maximum).Maximum
    peak_ws_mb   = ($records | Measure-Object -Property peak_ws_mb -Maximum).Maximum
    avg_priv_mb  = [Math]::Round(($records | Measure-Object -Property priv_mb -Average).Average, 2)
    cpu_delta_s  = $records[-1].cpu_delta_s
    cpu_pct      = [Math]::Round(($records[-1].cpu_delta_s / $elapsedSec) * 100.0, 2)
    max_threads  = ($records | Measure-Object -Property threads -Maximum).Maximum
    samples      = $records
}

$json = $summary | ConvertTo-Json -Depth 4
if ($OutJson) {
    Set-Content -Path $OutJson -Value $json -Encoding UTF8
}
Write-Output $json
