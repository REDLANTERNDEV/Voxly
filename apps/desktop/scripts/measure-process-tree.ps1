param(
  [Parameter(Mandatory = $true)][int[]]$RootProcessIds,
  [ValidateRange(10, 3600)][int]$DurationSeconds = 120,
  [ValidateRange(1, 30)][int]$IntervalSeconds = 2,
  [Parameter(Mandatory = $true)][string]$OutputPath
)

$ErrorActionPreference = 'Stop'
$samples = [System.Collections.Generic.List[object]]::new()
$previousCpu = @{}
$logicalProcessors = [Environment]::ProcessorCount
$started = Get-Date
$previousAt = $started

while (((Get-Date) - $started).TotalSeconds -lt $DurationSeconds) {
  # Read only process IDs, parents, names, CPU time and memory; never command
  # lines or window titles.
  $processRows = Get-CimInstance -Query 'SELECT ProcessId, ParentProcessId FROM Win32_Process'
  $ids = [System.Collections.Generic.HashSet[int]]::new()
  foreach ($rootId in $RootProcessIds) { [void]$ids.Add($rootId) }
  do {
    $added = $false
    foreach ($row in $processRows) {
      if ($ids.Contains([int]$row.ParentProcessId) -and $ids.Add([int]$row.ProcessId)) { $added = $true }
    }
  } while ($added)

  # The figure Task Manager shows as Memory: pages no other process shares.
  $privateWorkingSets = @{}
  try {
    foreach ($row in Get-CimInstance -Query 'SELECT IDProcess, WorkingSetPrivate FROM Win32_PerfRawData_PerfProc_Process') {
      $privateWorkingSets[[int]$row.IDProcess] = [long]$row.WorkingSetPrivate
    }
  } catch {
    # Without the counters, the sample still has its other figures.
    $privateWorkingSets = @{}
  }

  $now = Get-Date
  $elapsed = ($now - $previousAt).TotalSeconds
  $cpuDelta = 0.0
  $workingBytes = 0L
  $privateBytes = 0L
  $privateWorkingBytes = 0L
  $privateWorkingComplete = $true
  $processes = [System.Collections.Generic.List[object]]::new()
  $liveCount = 0
  $nextCpu = @{}
  foreach ($processId in $ids) {
    try {
      $process = Get-Process -Id $processId -ErrorAction Stop
      # Start time distinguishes a recycled PID from its earlier process.
      $key = "$processId/$($process.StartTime.ToUniversalTime().Ticks)"
      $cpu = [double]$process.CPU
      if ($previousCpu.ContainsKey($key)) { $cpuDelta += [Math]::Max(0, $cpu - $previousCpu[$key]) }
      $nextCpu[$key] = $cpu
      $workingBytes += $process.WorkingSet64
      $privateBytes += $process.PrivateMemorySize64
      # Missing for a process that started after the counters were read. The
      # total is then left out, because a partial one would read too low.
      $privateWorking = $privateWorkingSets[[int]$processId]
      if ($null -eq $privateWorking) { $privateWorkingComplete = $false } else { $privateWorkingBytes += $privateWorking }
      $processes.Add([pscustomobject]@{
        id = $processId
        name = $process.ProcessName
        privateWorkingSetMiB = $(if ($null -eq $privateWorking) { $null } else { [Math]::Round($privateWorking / 1MB, 2) })
      })
      $liveCount += 1
    } catch {
      # A child may exit between enumeration and sampling.
      continue
    }
  }
  $samples.Add([pscustomobject]@{
    elapsedSeconds = [Math]::Round(($now - $started).TotalSeconds, 2)
    processCount = $liveCount
    workingSetMiB = [Math]::Round($workingBytes / 1MB, 2)
    privateBytesMiB = [Math]::Round($privateBytes / 1MB, 2)
    privateWorkingSetMiB = $(if ($privateWorkingComplete -and $liveCount -gt 0) { [Math]::Round($privateWorkingBytes / 1MB, 2) } else { $null })
    cpuPercentOfMachine = $(if ($samples.Count -eq 0 -or $elapsed -le 0) { $null } else { [Math]::Round(100 * $cpuDelta / $elapsed / $logicalProcessors, 2) })
    processes = $processes
  })
  $previousCpu = $nextCpu
  $previousAt = $now
  Start-Sleep -Seconds $IntervalSeconds
}

[pscustomobject]@{
  schemaVersion = 2
  sampledAtUtc = $started.ToUniversalTime().ToString('o')
  logicalProcessors = $logicalProcessors
  intervalSeconds = $IntervalSeconds
  caveat = 'CPU is sampled and excludes work by processes that start and exit between samples. Working set totals may count shared pages more than once.'
  samples = $samples
} | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $OutputPath -Encoding utf8
