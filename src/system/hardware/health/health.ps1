# Solo lee. Cada bloque que falla queda en null, y la interfaz lo muestra como no disponible.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false
$storage = 'root\Microsoft\Windows\Storage'
function Raw($item, $name) { $item.CimInstanceProperties[$name].Value }
$report = @{}
try {
    $report.cpus = @(Get-CimInstance Win32_Processor | ForEach-Object {
        @{ name = [string]$_.Name; maker = [string]$_.Manufacturer; cores = $_.NumberOfCores
           threads = $_.NumberOfLogicalProcessors; mhz = $_.MaxClockSpeed
           cache = $_.L3CacheSize; socket = [string]$_.SocketDesignation }
    })
} catch {}
try {
    $board = Get-CimInstance Win32_BaseBoard | Select-Object -First 1
    $bios = Get-CimInstance Win32_BIOS | Select-Object -First 1
    $date = ''
    if ($bios.ReleaseDate) { $date = $bios.ReleaseDate.ToUniversalTime().ToString('yyyy-MM-dd') }
    $report.board = @{ maker = [string]$board.Manufacturer; name = [string]$board.Product
                       bios = [string]$bios.SMBIOSBIOSVersion; date = $date }
} catch {}
try {
    $report.modules = @(Get-CimInstance Win32_PhysicalMemory | ForEach-Object {
        @{ bank = [string]$_.BankLabel; slot = [string]$_.DeviceLocator; size = $_.Capacity
           maker = [string]$_.Manufacturer; part = [string]$_.PartNumber
           kind = $_.SMBIOSMemoryType; mhz = $_.ConfiguredClockSpeed
           millivolts = $_.ConfiguredVoltage }
    })
    $slots = Get-CimInstance Win32_PhysicalMemoryArray | Measure-Object MemoryDevices -Sum
    $report.slots = [int]$slots.Sum
} catch {}
try {
    # Los adaptadores virtuales, como los de una VPN, no cuelgan de PCI ni de USB.
    $report.networks = @(Get-CimInstance Win32_NetworkAdapter -Filter 'PhysicalAdapter=true' |
        Where-Object { $_.PNPDeviceID -match '^(PCI|USB)\\' } | ForEach-Object {
            $speed = $null
            if ($_.NetEnabled) { $speed = $_.Speed }
            @{ name = [string]$_.Name; maker = [string]$_.Manufacturer; speed = $speed }
        })
} catch {}
try {
    function Text($codes) { -join ($codes | Where-Object { $_ } | ForEach-Object { [char]$_ }) }
    $report.monitors = @(Get-CimInstance -Namespace root\wmi WmiMonitorID |
        Where-Object Active | ForEach-Object {
            @{ name = Text $_.UserFriendlyName; maker = Text $_.ManufacturerName
               year = $_.YearOfManufacture }
        })
} catch {}
try {
    $report.sounds = @(Get-CimInstance Win32_SoundDevice | ForEach-Object {
        @{ name = [string]$_.Name; maker = [string]$_.Manufacturer }
    })
} catch {}
try {
    $report.disks = @(Get-PhysicalDisk | ForEach-Object {
        $counter = $null
        try { $counter = $_ | Get-StorageReliabilityCounter } catch {}
        @{
            number = [string](Raw $_ 'DeviceId'); name = [string]$_.FriendlyName
            media = [int](Raw $_ 'MediaType'); health = [int](Raw $_ 'HealthStatus')
            size = $_.Size; firmware = [string]$_.FirmwareVersion
            bus = [string]$_.BusType; wear = $counter.Wear; hours = $counter.PowerOnHours
        }
    })
} catch {}
try {
    $report.volumes = @(Get-CimInstance -Namespace $storage MSFT_Volume |
        Where-Object { [string]$_.DriveLetter -match '[A-Z]' -and $_.Size -gt 0 } |
        Sort-Object DriveLetter | ForEach-Object {
            @{ letter = [string]$_.DriveLetter; health = [int](Raw $_ 'HealthStatus')
               size = $_.Size; free = $_.SizeRemaining }
        })
} catch {}
try {
    # AdapterRAM no pasa de 4 GB: el tamaño real está en el registro.
    $class = 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}'
    $memory = @{}
    foreach ($index in 0..15) {
        try {
            $key = Get-ItemProperty ('{0}\{1:d4}' -f $class, $index)
            $memory[$key.DriverDesc] = $key.'HardwareInformation.qwMemorySize'
        } catch {}
    }
    $report.gpus = @(Get-CimInstance Win32_VideoController | ForEach-Object {
        @{ name = [string]$_.Name; code = [int]$_.ConfigManagerErrorCode
           driver = [string]$_.DriverVersion; maker = [string]$_.AdapterCompatibility
           memory = $memory[[string]$_.Name]; width = $_.CurrentHorizontalResolution
           height = $_.CurrentVerticalResolution; hertz = $_.CurrentRefreshRate }
    })
} catch {}
try {
    $report.devices = @(Get-CimInstance Win32_PnPEntity -Filter 'ConfigManagerErrorCode<>0' |
        ForEach-Object { @{ name = [string]$_.Name; code = [int]$_.ConfigManagerErrorCode } })
} catch {}
try {
    $battery = Get-CimInstance Win32_Battery | Select-Object -First 1
    if ($battery) {
        $report.battery = @{ charge = $battery.EstimatedChargeRemaining }
        try {
            $full = Get-CimInstance -Namespace root\wmi BatteryFullChargedCapacity
            $design = Get-CimInstance -Namespace root\wmi BatteryStaticData
            $report.battery.full = @($full)[0].FullChargedCapacity
            $report.battery.design = @($design)[0].DesignedCapacity
        } catch {}
    }
} catch {}
try {
    $names = 'disk', 'Display', 'Microsoft-Windows-WHEA-Logger',
        'Microsoft-Windows-MemoryDiagnostics-Results'
    $providers = ($names | ForEach-Object { "@Name='$_'" }) -join ' or '
    $filter = "*[System[(Provider[$providers] or " +
        "(Provider[@Name='Microsoft-Windows-Kernel-Power'] and EventID=41)) and " +
        'TimeCreated[timediff(@SystemTime) <= 2592000000]]]'
    $report.events = @(Get-WinEvent -LogName System -FilterXPath $filter -MaxEvents 500 |
        ForEach-Object {
            $data = ''
            if ($_.Properties.Count -gt 0) { $data = [string]$_.Properties[0].Value }
            @{ provider = $_.ProviderName; id = $_.Id; level = [int]$_.Level; data = $data
               time = ([DateTimeOffset]$_.TimeCreated).ToUnixTimeSeconds() }
        })
} catch {
    if ($_.FullyQualifiedErrorId -like 'NoMatchingEventsFound*') { $report.events = @() }
}
$report | ConvertTo-Json -Depth 4 -Compress
