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
for ($i = 1; $i -le $Samples; $i++) {
    $proc = Get-Process -Name "YiIMEServer" -ErrorAction SilentlyContinue | Select-Object -First 1
    if (-not $proc) {
        Write-Error "YiIMEServer process not found. Run with -DryRun to validate schema only."
        exit 1
    }
    $records += [PSCustomObject]@{
        sample    = $i
        timestamp = (Get-Date).ToString("o")
        tier      = $Tier
        ws_mb     = [Math]::Round($proc.WorkingSet64 / 1MB, 2)
        priv_mb   = [Math]::Round($proc.PrivateMemorySize64 / 1MB, 2)
        handles   = $proc.HandleCount
        threads   = $proc.Threads.Count
    }
    if ($i -lt $Samples) {
        Start-Sleep -Milliseconds $IntervalMs
    }
}

$summary = [PSCustomObject]@{
    tier        = $Tier
    sample_count = $records.Count
    avg_ws_mb   = [Math]::Round(($records | Measure-Object -Property ws_mb -Average).Average, 2)
    max_ws_mb   = ($records | Measure-Object -Property ws_mb -Maximum).Maximum
    avg_priv_mb = [Math]::Round(($records | Measure-Object -Property priv_mb -Average).Average, 2)
    max_threads = ($records | Measure-Object -Property threads -Maximum).Maximum
    samples     = $records
}

$json = $summary | ConvertTo-Json -Depth 4
if ($OutJson) {
    Set-Content -Path $OutJson -Value $json -Encoding UTF8
}
Write-Output $json
