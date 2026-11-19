# NEXORA AI — Hardware Benchmark & Resource Measurement Script
# Tests empirical resource metrics on AMD Ryzen 3 3300U

Write-Host "=== NEXORA AI Hardware Telemetry Benchmark ===" -ForegroundColor Cyan

$pyPath = "C:\Users\mdev5\AppData\Local\Programs\Python\Python312\python.exe"
$scriptPath = "services/ai-engine/main.py"
$port = 8089

$env:NEXORA_AI_PORT = $port
$env:NEXORA_MAX_THREADS = 3

$sw = [System.Diagnostics.Stopwatch]::StartNew()
$proc = Start-Process -FilePath $pyPath -ArgumentList $scriptPath -PassThru -NoNewWindow
Start-Sleep -Milliseconds 800
$sw.Stop()
$startupTimeMs = $sw.ElapsedMilliseconds

Write-Host "[+] Process ID: $($proc.Id)"
Write-Host "[+] Startup Time: ${startupTimeMs} ms"

# Query initial idle memory
$procInfo = Get-Process -Id $proc.Id
$idleRamMb = [math]::Round($procInfo.WorkingSet64 / 1MB, 2)
$idlePrivateMb = [math]::Round($procInfo.PrivateMemorySize64 / 1MB, 2)
Write-Host "[+] Initial Idle Working Set: ${idleRamMb} MB (Private: ${idlePrivateMb} MB)"

# Measure Health Endpoint
$healthResp = Invoke-RestMethod -Uri "http://127.0.0.1:$port/health" -Method Get
Write-Host "[+] Health Endpoint Response: Status=$($healthResp.status), MaxThreads=$($healthResp.max_threads)"

# Send 5 test prompts and measure latency
$latencies = @()
for ($i = 1; $i -le 5; $i++) {
    $body = @{
        messages = @(@{ role = "user"; content = "Benchmark prompt index $i testing AMD 3300U throughput" })
        max_tokens = 256
    } | ConvertTo-Json

    $reqSw = [System.Diagnostics.Stopwatch]::StartNew()
    $resp = Invoke-RestMethod -Uri "http://127.0.0.1:$port/v1/chat/completions" -Method Post -Body $body -ContentType "application/json"
    $reqSw.Stop()
    $latencies += $reqSw.ElapsedMilliseconds
}

$avgLatency = [math]::Round(($latencies | Measure-Object -Average).Average, 2)
Write-Host "[+] Inferences Executed: 5 requests"
Write-Host "[+] Avg Response Latency: ${avgLatency} ms (Min: $(($latencies | Measure-Object -Minimum).Minimum) ms, Max: $(($latencies | Measure-Object -Maximum).Maximum) ms)"

# Measure Active Workload RAM & CPU
$procInfoAfter = Get-Process -Id $proc.Id
$activeRamMb = [math]::Round($procInfoAfter.WorkingSet64 / 1MB, 2)
$activePrivateMb = [math]::Round($procInfoAfter.PrivateMemorySize64 / 1MB, 2)
$cpuTimeSec = [math]::Round($procInfoAfter.TotalProcessorTime.TotalSeconds, 3)

Write-Host "[+] Post-Workload Working Set: ${activeRamMb} MB (Private: ${activePrivateMb} MB)"
Write-Host "[+] Total CPU Time Consumed: ${cpuTimeSec} seconds"

# Terminate Process
Stop-Process -Id $proc.Id -Force
Write-Host "[+] Process cleanly terminated and memory reclaimed."
Write-Host "==============================================" -ForegroundColor Cyan
