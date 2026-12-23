# Runs the functions of the .bat file on virtual disks laid out like a PC
# whose Windows disk has no EFI partition. Needs administrator rights.
$ErrorActionPreference = 'Stop'
$bat = Join-Path $PSScriptRoot 'start-windowsa-z-jego-dysku.bat'
$env:HACKOS_TEST = '1'
. ([ScriptBlock]::Create([IO.File]::ReadAllText($bat, [Text.Encoding]::UTF8)))
Remove-Item Env:HACKOS_TEST

function Assert($Condition, [string]$What) {
  if (-not $Condition) { throw "FAILED: $What" }
  Write-Host "ok: $What"
}
function Get-Layout([int]$Disk) {
  (Get-Parts $Disk | ForEach-Object { "$($_.Guid) $($_.GptType) $($_.Offset) $($_.Size)" }) -join "`n"
}
function New-TestDisk([string]$File, [int]$SizeMb) {
  $script = Join-Path $env:RUNNER_TEMP 'vdisk.txt'
  "create vdisk file=`"$File`" maximum=$SizeMb type=expandable`r`nattach vdisk" | Set-Content $script -Encoding ascii
  diskpart.exe /s $script | Out-Host
  $number = (Get-DiskImage -ImagePath $File | Get-Disk).Number
  Initialize-Disk -Number $number -PartitionStyle GPT
  $number
}

$files = 'windows.vhdx', 'linux.vhdx' | ForEach-Object { Join-Path $env:RUNNER_TEMP $_ }
try {
  # Windows, recovery and data partitions, no EFI partition and no free space.
  $main = [int]@(New-TestDisk $files[0] 40000)[-1]
  New-Partition -DiskNumber $main -Size 15GB -DriveLetter W | Format-Volume -FileSystem NTFS -Confirm:$false | Out-Null
  New-Partition -DiskNumber $main -Size 1GB -GptType '{de94bba4-06d1-4d40-a16a-bfd50179d6ac}' | Out-Null
  New-Partition -DiskNumber $main -UseMaximumSize -DriveLetter Q | Format-Volume -FileSystem NTFS -Confirm:$false | Out-Null
  $random = New-Object byte[] (50MB)
  (New-Object Random 1).NextBytes($random)
  [IO.File]::WriteAllBytes('Q:\data.bin', $random)
  $hash = (Get-FileHash 'Q:\data.bin').Hash

  # The other disk: an EFI partition that starts both systems, and Linux.
  $other = [int]@(New-TestDisk $files[1] 8000)[-1]
  $esp = New-Partition -DiskNumber $other -Size 1GB -GptType $EspType
  Format-Volume -Partition $esp -FileSystem FAT32 -Confirm:$false | Out-Null
  Add-PartitionAccessPath -DiskNumber $other -PartitionNumber $esp.PartitionNumber -AccessPath 'R:\'
  New-Item -ItemType Directory 'R:\EFI\ubuntu', 'R:\EFI\Microsoft\Boot' | Out-Null
  'grub' | Set-Content 'R:\EFI\ubuntu\grubx64.efi'
  Remove-PartitionAccessPath -DiskNumber $other -PartitionNumber $esp.PartitionNumber -AccessPath 'R:\'
  New-Partition -DiskNumber $other -UseMaximumSize -GptType '{0fc63daf-8483-4772-8e79-3d69d8477de4}' | Out-Null
  $folders = @(Get-EfiFolders (Get-Esps $other)[0])
  Assert (($folders -contains 'ubuntu') -and ($folders -contains 'Microsoft')) "EFI folders are read without a drive letter: $($folders -join ', ')"
  Show-Disks $main
  $otherBefore = Get-Layout $other

  Assert ((Get-Esps $main).Count -eq 0) 'the Windows disk starts without an EFI partition'
  $shrink = Select-ShrinkLetter (Get-Disk -Number $main) 'W'
  Assert ($shrink -eq 'Q') "the data partition is chosen, not the system one: $shrink"
  Assert ([string](Repair-Volume -DriveLetter Q -Scan) -eq 'NoErrorsFound') 'a healthy volume passes the scan'
  Assert-NotEncrypted @('C')

  # A failure after the partition was created puts everything back.
  $before = Get-Layout $main
  $message = ''
  try { New-WindowsBoot $main 'Q' 'C:\NoSuchWindows' } catch { $message = $_.Exception.Message }
  Write-Host $message
  Assert ($message -match 'cofni') 'the failed attempt reports that it was undone'
  Assert ((Get-Layout $main) -eq $before) 'all partitions are exactly as before the failure'
  Assert ((Get-FileHash 'Q:\data.bin').Hash -eq $hash) 'data is intact after the failure'
  $message = ''
  try { New-WindowsBoot $other 'Q' $env:SystemRoot } catch { $message = $_.Exception.Message }
  Assert ($message -match 'innym dysku') 'a partition of another disk is refused'
  Assert ((Get-Layout $other) -eq $otherBefore) 'the other disk is untouched by the refusal'

  # The whole program, as if Windows were installed on the first test disk.
  Write-Host "Firmware type: $((Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control').PEFirmwareType), $env:firmware_type"
  function Test-Uefi { $true }
  function Read-Host { $script:answer }
  $systemDrive = $env:SystemDrive
  $env:SystemDrive = 'W:'
  try {
    $script:answer = 'NIE'
    $text = Invoke-Main 6>&1 | Out-String
    Write-Host $text
    Assert ($text -match 'Przerwano' -and (Get-Layout $main) -eq $before) 'another answer than TAK changes nothing'
    $script:answer = 'TAK'
    $text = Invoke-Main 6>&1 | Out-String
    Write-Host $text
    Assert ($text -match 'Gotowe\.') 'the program finishes'
    $after = Get-Layout $main
    $text = Invoke-Main 6>&1 | Out-String
    Assert ($text -match 'F12' -and (Get-Layout $main) -eq $after) 'a second run only says which disk to start'
  } finally { $env:SystemDrive = $systemDrive }
  $new = @(Get-Esps $main)
  Assert ($new.Count -eq 1 -and $new[0].Size -eq 500MB) 'one EFI partition of 500 MB exists'
  Assert (@(Get-EfiFolders $new[0]) -contains 'Microsoft') 'it holds the Windows boot files'
  Assert (([string]$new[0].DriveLetter) -notmatch '[A-Za-z]') 'it has no drive letter afterwards'
  Assert ((Get-FileHash 'Q:\data.bin').Hash -eq $hash) 'data is intact after shrinking'
  Assert ([string](Repair-Volume -DriveLetter Q -Scan) -eq 'NoErrorsFound') 'the shrunk volume has no errors'
  Assert ((Get-Layout $other) -eq $otherBefore) 'the disk with Linux is untouched'
  Show-Disks $main
} finally {
  foreach ($file in $files) { if (Test-Path $file) { Dismount-DiskImage -ImagePath $file | Out-Null } }
}

# The file as a double click starts it, on the real disk of this machine.
$output = 'NIE' | & cmd.exe /d /c "`"$bat`"" | Out-String
Write-Host $output
Assert ($output -match 'Start Windowsa z jego' -and $output -match 'Dysk 0') 'the .bat file starts and lists the disks'
Assert ($output -notmatch 'Gotowe\.') 'nothing was changed without TAK'
