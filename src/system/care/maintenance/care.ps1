# Se ejecuta como administrador. Solo cambia algo si se pide 'repair'.
# El codigo de salida es 100 + 10 * discos + Windows. En cada uno: 0 bien, 1 mal, 2 no se pudo, 9 no se pidio.
# Al reparar, ademas: 3 si las copias quedaron bien pero algun archivo en uso no.
$env:PSModulePath = [Environment]::GetEnvironmentVariable('PSModulePath', 'Machine')
$disks = 9
$system = 9
if ($jobs -contains 'disks') {
  try {
    $disks = 0
    $volumes = Get-Volume | Where-Object { $_.DriveType -eq 'Fixed' -and $_.DriveLetter -and $_.FileSystemType -eq 'NTFS' }
    foreach ($volume in $volumes) {
      $result = Repair-Volume -DriveLetter $volume.DriveLetter -Scan -ErrorAction Stop
      if ([string]$result -ne 'NoErrorsFound') { $disks = 1 }
    }
  } catch { $disks = 2 }
}
if ($jobs -contains 'windows') {
  try {
    $image = Repair-WindowsImage -Online -ScanHealth -ErrorAction Stop
    $system = [int]([string]$image.ImageHealthState -ne 'Healthy')
  } catch { $system = 2 }
}
if ($jobs -contains 'repair') {
  try {
    $image = Repair-WindowsImage -Online -RestoreHealth -ErrorAction Stop
    if ([string]$image.ImageHealthState -ne 'Healthy') { $system = 1 }
    else {
      & ($env:SystemRoot + '\System32\sfc.exe') /scannow | Out-Null
      if ($LASTEXITCODE -eq 0) { $system = 0 } else { $system = 3 }
    }
  } catch { $system = 2 }
}
exit (100 + 10 * $disks + $system)
