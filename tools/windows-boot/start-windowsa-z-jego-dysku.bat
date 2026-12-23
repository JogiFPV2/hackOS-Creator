<# : hackOS Creator
@echo off
chcp 65001 >nul
set "HACKOS_SELF=%~f0"
net session >nul 2>&1
if errorlevel 1 (
  powershell -NoProfile -Command "Start-Process -FilePath $env:HACKOS_SELF -Verb RunAs"
  exit /b
)
powershell -NoProfile -ExecutionPolicy Bypass -Command "& ([ScriptBlock]::Create([IO.File]::ReadAllText($env:HACKOS_SELF, [Text.Encoding]::UTF8)))"
pause
exit /b
#>

# Tworzy na dysku z Windowsem własną partycję startową (EFI), gdy Windows
# startuje z innego dysku. Na pozostałych dyskach niczego nie zapisuje:
# stara partycja startowa i Linux zostają tam, gdzie były.

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
try { [Console]::OutputEncoding = [Text.Encoding]::UTF8 } catch {}

$EspType = '{c12a7328-f81f-11d2-ba4b-00a0c93ec93b}'
$BasicType = '{ebd0a0a2-b9e5-4433-87c0-68b6b72699c7}'
$LinuxTypes = '{0fc63daf-8483-4772-8e79-3d69d8477de4}', '{4f68bce3-e8cd-4db1-96e7-fbcaf984b709}', '{0657fd6d-a4ab-43c4-84e5-0933c84b4f4f}',
  '{e6d6d379-f507-44c2-a23c-238f2a3df928}', '{ca7d7ccb-63ed-4c53-861c-1742536059cc}', '{933ac7e1-2eb4-4f13-b844-0e14e2aef915}',
  '{bc13c2ff-59e6-4262-a352-b275fd6f7172}'
$EspSize = 500MB
$ShrinkBy = 512MB

function Get-Parts([int]$Disk) {
  @(Get-Partition -DiskNumber $Disk -ErrorAction SilentlyContinue | Sort-Object Offset)
}

function Get-Esps([int]$Disk) {
  @(Get-Parts $Disk | Where-Object { ([string]$_.GptType).ToLower() -eq $EspType })
}

# Nazwy folderów w EFI na partycji startowej. Tylko odczyt, bez nadawania litery.
function Get-EfiFolders($Partition) {
  $path = @($Partition.AccessPaths | Where-Object { $_ -like '\\?\Volume*' })[0]
  if (-not $path) { return $null }
  $names = & cmd.exe /d /c "dir /b /ad ""$($path)EFI"" 2>nul"
  if ($LASTEXITCODE -ne 0) { return $null }
  @($names)
}

function Format-Size([uint64]$Bytes) { '{0:N0} GB' -f ($Bytes / 1e9) }

function Show-Disks([int]$WindowsDisk) {
  foreach ($disk in @(Get-Disk | Sort-Object Number)) {
    Write-Host ''
    Write-Host ('Dysk {0}: {1}, {2}' -f $disk.Number, $disk.FriendlyName, (Format-Size $disk.Size)) -ForegroundColor Cyan
    if ($disk.Number -eq $WindowsDisk) { Write-Host '  - jest na nim Windows' }
    foreach ($part in Get-Parts $disk.Number) {
      if ($LinuxTypes -contains ([string]$part.GptType).ToLower()) {
        Write-Host ('  - partycja {0} ({1}): Linux' -f $part.PartitionNumber, (Format-Size $part.Size))
      }
    }
    $esps = @(Get-Esps $disk.Number)
    if ($esps.Count -eq 0) { Write-Host '  - nie ma partycji startowej (EFI)' }
    foreach ($esp in $esps) {
      $folders = Get-EfiFolders $esp
      $text = if ($null -eq $folders) { 'nie udało się odczytać zawartości' } else { 'programy startowe: ' + ($folders -join ', ') }
      Write-Host ('  - partycja startowa (EFI) nr {0}: {1}' -f $esp.PartitionNumber, $text)
    }
    if ($disk.IsSystem) { Write-Host '  - z tego dysku komputer uruchomił teraz Windowsa' -ForegroundColor Yellow }
  }
  Write-Host ''
}

function Assert-NotEncrypted([string[]]$Letters) {
  try {
    $volumes = @(Get-CimInstance -Namespace 'root/cimv2/Security/MicrosoftVolumeEncryption' -ClassName Win32_EncryptableVolume)
  } catch { throw 'Nie udało się sprawdzić, czy dysk jest zaszyfrowany funkcją BitLocker.' }
  foreach ($letter in $Letters) {
    $volume = @($volumes | Where-Object { $_.DriveLetter -eq "${letter}:" })[0]
    if ($volume -and ($volume.ProtectionStatus -ne 0 -or $volume.ConversionStatus -ne 0)) {
      throw "Dysk ${letter}: jest zaszyfrowany funkcją BitLocker. Najpierw trzeba ją wyłączyć."
    }
  }
}

# Partycja do zmniejszenia o 512 MB. $null, gdy na dysku jest już wolne miejsce.
function Select-ShrinkLetter($Disk, [char]$SystemLetter) {
  if ($Disk.LargestFreeExtent -ge $ShrinkBy) { return $null }
  $found = @()
  foreach ($part in Get-Parts $Disk.Number) {
    if (([string]$part.GptType).ToLower() -ne $BasicType -or ([string]$part.DriveLetter) -notmatch '^[A-Za-z]$') { continue }
    $volume = Get-Volume -Partition $part
    if ($volume.FileSystem -ne 'NTFS' -or $volume.SizeRemaining -lt 5GB) { continue }
    if ((Get-PartitionSupportedSize -DiskNumber $Disk.Number -PartitionNumber $part.PartitionNumber).SizeMin -gt $part.Size - $ShrinkBy) { continue }
    $found += [pscustomobject]@{ Letter = [string]$part.DriveLetter; System = ($part.DriveLetter -eq $SystemLetter); Free = $volume.SizeRemaining }
  }
  # Dysk z danymi ma pierwszeństwo przed C:.
  $best = @($found | Sort-Object System, @{ Expression = 'Free'; Descending = $true })[0]
  if (-not $best) { throw 'Na dysku z Windowsem nie ma partycji, którą można bezpiecznie zmniejszyć o 512 MB.' }
  $best.Letter
}

function Get-FreeLetter {
  $used = @(Get-PSDrive -PSProvider FileSystem | ForEach-Object { $_.Name.ToUpper() }) + @(Get-Volume | ForEach-Object { [string]$_.DriveLetter })
  $free = @('S', 'T', 'U', 'V', 'W', 'X', 'Y', 'Z' | Where-Object { $used -notcontains $_ })[0]
  if (-not $free) { throw 'Brakuje wolnej litery dysku.' }
  $free
}

# Tablice partycji wszystkich dysków poza wskazanym, do porównania przed i po.
function Get-OtherDisks([int]$Except) {
  (@(Get-Disk | Where-Object Number -ne $Except | Sort-Object Number | ForEach-Object {
    $disk = $_
    foreach ($part in Get-Parts $disk.Number) { '{0}|{1}|{2}|{3}|{4}|{5}' -f $disk.Number, $disk.SerialNumber, $part.Guid, $part.GptType, $part.Offset, $part.Size }
  }) -join "`n")
}

function Test-BootFiles([string]$Root, [string]$SystemDrive) {
  foreach ($file in 'EFI\Microsoft\Boot\bootmgfw.efi', 'EFI\Boot\bootx64.efi') {
    $path = Join-Path $Root $file
    if (-not (Test-Path -LiteralPath $path)) { throw "Brakuje pliku $file na nowej partycji." }
    if ((Get-AuthenticodeSignature -LiteralPath $path).Status -ne 'Valid') { throw "Plik $file nie ma poprawnego podpisu Microsoftu." }
  }
  $store = & bcdedit.exe /store (Join-Path $Root 'EFI\Microsoft\Boot\BCD') /enum all /v | Out-String
  if ($LASTEXITCODE -ne 0 -or $store -notmatch 'winload\.efi' -or $store -notmatch [regex]::Escape("partition=$SystemDrive")) {
    throw 'Nowa konfiguracja startowa nie wskazuje na tego Windowsa.'
  }
}

# Tworzy partycję startową na dysku $DiskNumber. Po błędzie usuwa tylko
# partycję, którą sama utworzyła, i przywraca rozmiar zmniejszonej.
function New-WindowsBoot([int]$DiskNumber, [string]$ShrinkLetter, [string]$WindowsDir) {
  $others = Get-OtherDisks $DiskNumber
  $drive = (Split-Path -Qualifier $WindowsDir)
  $created = $null
  $path = $null
  $original = $null
  try {
    if ($ShrinkLetter) {
      $part = Get-Partition -DriveLetter $ShrinkLetter
      if ($part.DiskNumber -ne $DiskNumber) { throw "Partycja ${ShrinkLetter}: jest na innym dysku." }
      Write-Host "Zmniejszam partycję ${ShrinkLetter}: o 512 MB..."
      $size = $part.Size
      Resize-Partition -DriveLetter $ShrinkLetter -Size ($size - $ShrinkBy)
      $original = $size
    }
    Write-Host 'Tworzę partycję startową...'
    $created = New-Partition -DiskNumber $DiskNumber -Size $EspSize -GptType $EspType
    Format-Volume -Partition $created -FileSystem FAT32 -NewFileSystemLabel 'SYSTEM' -Confirm:$false | Out-Null
    $letter = Get-FreeLetter
    Add-PartitionAccessPath -DiskNumber $DiskNumber -PartitionNumber $created.PartitionNumber -AccessPath "${letter}:\"
    $path = "${letter}:\"
    Write-Host 'Wgrywam pliki startowe Windowsa...'
    # Z opcją /s program nie zmienia kolejności startu zapisanej w płycie głównej.
    $output = & bcdboot.exe $WindowsDir /s "${letter}:" /f UEFI 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0) { throw "bcdboot zgłosił błąd: $output" }
    Write-Host 'Sprawdzam zapisane pliki...'
    Test-BootFiles $path $drive
    if ((Get-OtherDisks $DiskNumber) -ne $others) { throw 'Układ partycji innego dysku zmienił się w trakcie pracy.' }
  } catch {
    $problem = $_.Exception.Message
    Write-Host 'Wystąpił błąd, cofam zmiany...' -ForegroundColor Yellow
    try {
      if ($created) {
        $mine = @(Get-Parts $DiskNumber | Where-Object { $_.Guid -eq $created.Guid })
        if ($mine.Count -ne 1) { throw 'nie znaleziono utworzonej partycji' }
        if ($path) { Remove-PartitionAccessPath -DiskNumber $DiskNumber -PartitionNumber $mine[0].PartitionNumber -AccessPath $path }
        Remove-Partition -DiskNumber $DiskNumber -PartitionNumber $mine[0].PartitionNumber -Confirm:$false
      }
      if ($original) { Resize-Partition -DriveLetter $ShrinkLetter -Size $original }
    } catch { throw "$problem Nie udało się też cofnąć wszystkich zmian: $($_.Exception.Message)" }
    throw "$problem Zmiany zostały cofnięte."
  }
  Remove-PartitionAccessPath -DiskNumber $DiskNumber -PartitionNumber $created.PartitionNumber -AccessPath $path
}

function Test-Uefi { (Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control').PEFirmwareType -eq 2 }

function Invoke-Main {
  Write-Host 'Start Windowsa z jego własnego dysku' -ForegroundColor Green
  $letter = ([string]$env:SystemDrive)[0]
  $disk = Get-Disk -Number (Get-Partition -DriveLetter $letter).DiskNumber
  Show-Disks $disk.Number
  if (-not (Test-Uefi)) { throw 'Ten komputer nie uruchomił Windowsa w trybie UEFI.' }

  $esps = @(Get-Esps $disk.Number)
  if ($disk.IsSystem) {
    Write-Host "Windows uruchomił się z własnego dysku ($($disk.FriendlyName)). Nic nie trzeba zmieniać." -ForegroundColor Green
    Write-Host 'Możesz wyłączyć komputer, odłączyć drugi dysk i sprawdzić, czy Windows startuje bez niego.'
    return
  }
  if ($esps.Count -gt 0) {
    if (@(Get-EfiFolders $esps[0]) -contains 'Microsoft') {
      Write-Host "Dysk $($disk.FriendlyName) ma już pliki startowe Windowsa, ale komputer uruchomił się z innego dysku." -ForegroundColor Yellow
      Write-Host "Uruchom komputer ponownie, otwórz menu startowe (w komputerach Acer zwykle klawisz F12) i wybierz $($disk.FriendlyName). Potem uruchom ten plik jeszcze raz."
      return
    }
    throw 'Dysk z Windowsem ma już partycję startową, ale bez plików Windowsa. Niczego nie zmieniam.'
  }
  if ($disk.PartitionStyle -ne 'GPT') { throw 'Dysk z Windowsem nie używa tablicy partycji GPT.' }
  if ($disk.IsReadOnly -or $disk.IsOffline -or $disk.HealthStatus -ne 'Healthy') { throw 'Windows zgłasza problem z dyskiem, na którym jest zainstalowany.' }

  $shrink = Select-ShrinkLetter $disk $letter
  Assert-NotEncrypted (@([string]$letter, $shrink) | Where-Object { $_ })
  if ($shrink) {
    Write-Host "Sprawdzam, czy na partycji ${shrink}: nie ma błędów (może to potrwać kilka minut)..."
    if ([string](Repair-Volume -DriveLetter $shrink -Scan) -ne 'NoErrorsFound') {
      throw "Partycja ${shrink}: ma błędy. Najpierw napraw ją poleceniem: chkdsk ${shrink}: /f"
    }
  }

  Write-Host ''
  Write-Host "Zmiany będą tylko na dysku $($disk.Number): $($disk.FriendlyName), $(Format-Size $disk.Size)" -ForegroundColor Cyan
  if ($shrink) { Write-Host "  1. Partycja ${shrink}: będzie mniejsza o 512 MB. Pliki na niej zostają." }
  else { Write-Host '  1. Nowa partycja powstanie w wolnym miejscu na dysku.' }
  Write-Host '  2. Powstanie nowa partycja startowa (500 MB) z plikami startowymi Windowsa.'
  Write-Host 'Na innych dyskach nic się nie zmieni. Linux nadal będzie potrzebował swojego dysku.'
  Write-Host 'Przed zmianą partycji warto mieć kopię ważnych plików.' -ForegroundColor Yellow
  Write-Host ''
  if ((Read-Host 'Wpisz TAK, aby kontynuować').Trim() -cne 'TAK') { Write-Host 'Przerwano. Nic nie zostało zmienione.'; return }

  # Pytanie mogło długo czekać: dysk musi być nadal ten sam.
  $now = Get-Disk -Number (Get-Partition -DriveLetter $letter).DiskNumber
  if ($now.UniqueId -ne $disk.UniqueId -or $now.Size -ne $disk.Size -or @(Get-Esps $now.Number).Count -ne 0) { throw 'Dyski zmieniły się od czasu sprawdzenia. Uruchom ten plik jeszcze raz.' }
  New-WindowsBoot $now.Number $shrink $env:SystemRoot

  Show-Disks $now.Number
  Write-Host 'Gotowe.' -ForegroundColor Green
  Write-Host 'Nie odłączaj jeszcze drugiego dysku. Teraz:'
  Write-Host '  1. Uruchom komputer ponownie i otwórz menu startowe (w komputerach Acer zwykle klawisz F12).'
  Write-Host "  2. Wybierz dysk $($now.FriendlyName)."
  Write-Host '  3. W Windowsie uruchom ten plik jeszcze raz. Sprawdzi, czy Windows wystartował z własnego dysku.'
}

if ($env:HACKOS_TEST -eq '1') { return }
try { Invoke-Main } catch {
  Write-Host ''
  Write-Host ('ZATRZYMANO: ' + $_.Exception.Message) -ForegroundColor Red
  Write-Host 'Zrób zdjęcie tego okna i wyślij je do wątku.'
}
