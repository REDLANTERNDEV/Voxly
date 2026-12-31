# Installs, updates and removes Voxly Preview beside a stand-in for an installed Voxly, and
# looks at what each step leaves. For a computer that is thrown away afterwards.
param(
  [Parameter(Mandatory)] [string] $Installer,
  [Parameter(Mandatory)] [string] $Version,
  # The same program as version 99.0.0.
  [Parameter(Mandatory)] [string] $Newer
)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'This changes what is installed, so it runs on GitHub only' }

$folder = Join-Path $env:ProgramFiles 'Voxly Preview'
$program = Join-Path $folder 'voxly-preview.exe'
$startMenu = Join-Path $env:ProgramData 'Microsoft\Windows\Start Menu\Programs'
$shortcut = Join-Path $startMenu 'Voxly Preview.lnk'
$entry = 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\app.voxly.preview'
$links = 'HKCU:\Software\Classes\voxly'
$notifications = 'HKCU:\Software\Classes\AppUserModelId\app.voxly.preview'

function Expect($what, $holds) {
  if (!$holds) { throw "Not so: $what" }
  Write-Output "ok: $what"
}

function Start-Setup($file, $options) {
  (Start-Process -FilePath $file -ArgumentList $options -Wait -PassThru).ExitCode
}

function New-File($path, $text) {
  New-Item -ItemType Directory -Force (Split-Path $path) | Out-Null
  Set-Content -LiteralPath $path -Value $text
}

function New-Entry($key, $name, $value) {
  New-Item -Force $key | Out-Null
  Set-ItemProperty -LiteralPath $key -Name $name -Value $value
}

# What an installed Voxly has: names from apps/desktop/src-tauri/tauri.conf.json.
$today = Get-Content -Raw (Join-Path $PSScriptRoot '../../desktop/src-tauri/tauri.conf.json') | ConvertFrom-Json
$todaysFiles = @(
  (Join-Path $env:ProgramFiles "$($today.productName)\voxly-desktop.exe"),
  (Join-Path $startMenu "$($today.productName).lnk"),
  (Join-Path $env:APPDATA "$($today.identifier)\kept.json"),
  (Join-Path $env:LOCALAPPDATA "$($today.identifier)\kept.json")
)
$todaysKeys = @(
  "HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$($today.productName)",
  'HKLM:\Software\Classes\voxly',
  'HKLM:\Software\Classes\voxly\shell\open\command'
)
foreach ($file in $todaysFiles) { New-File $file "today's $file" }
foreach ($key in $todaysKeys) { New-Entry $key '(default)' "today's $key" }

function Expect-Today($when) {
  foreach ($file in $todaysFiles) {
    if ((Get-Content -LiteralPath $file) -ne "today's $file") { throw "$when changed $file" }
  }
  foreach ($key in $todaysKeys) {
    if ((Get-Item -LiteralPath $key).GetValue('') -ne "today's $key") { throw "$when changed $key" }
  }
  Write-Output "ok: $when changes nothing of an installed Voxly"
}

# What a member has once they used Preview.
$kept = @(
  (Join-Path $env:APPDATA 'app.voxly.preview\settings.json'),
  (Join-Path $env:APPDATA 'app.voxly.preview\installations.json'),
  (Join-Path $env:APPDATA 'app.voxly.preview\places.json'),
  (Join-Path $env:LOCALAPPDATA 'app.voxly.preview\sessions\a.session'),
  (Join-Path $env:LOCALAPPDATA 'app.voxly.preview\window.json'),
  (Join-Path $env:LOCALAPPDATA 'app.voxly.preview\sound.json'),
  (Join-Path $env:TEMP 'voxly-preview.log')
)
foreach ($file in $kept) { New-File $file "kept in $file" }

function Expect-Kept($when) {
  foreach ($file in $kept) {
    if ((Get-Content -LiteralPath $file) -ne "kept in $file") { throw "$when changed $file" }
  }
  Write-Output "ok: $when keeps sign-ins, addresses, settings and the log"
}

function Expect-Removed {
  # The uninstaller goes on from a copy of itself.
  for ($i = 0; $i -lt 60 -and ((Test-Path $entry) -or (Test-Path $folder)); $i++) { Start-Sleep -Milliseconds 500 }
  Expect 'the folder is gone' (!(Test-Path $folder))
  Expect 'the entry among the installed programs is gone' (!(Test-Path $entry))
  Expect 'the shortcut is gone' (!(Test-Path $shortcut))
  Expect 'the name on notifications is gone' (!(Test-Path $notifications))
}

Expect 'installing works' ((Start-Setup $Installer '/S') -eq 0)
Expect 'the program is there' (Test-Path $program)
$file = (Get-Item $program).VersionInfo
Expect 'the file has its name and version' ($file.FileDescription -eq 'Voxly Preview' -and $file.FileVersion -eq $Version)
$installed = Get-ItemProperty $entry
Expect 'Windows knows its name' ($installed.DisplayName -eq 'Voxly Preview')
Expect 'Windows knows its version' ($installed.DisplayVersion -eq $Version)
Expect 'the program finds its own folder' ($installed.InstallLocation -eq $folder)
$item = (New-Object -ComObject Shell.Application).NameSpace($startMenu).ParseName('Voxly Preview.lnk')
Expect 'the shortcut opens the program' ($item.GetLink.Path -eq $program)
Expect 'the shortcut has the ID for notifications' ($item.ExtendedProperty('System.AppUserModel.ID') -eq 'app.voxly.preview')
$write = [Security.AccessControl.FileSystemRights]'Write,Delete,ChangePermissions,TakeOwnership'
$everyone = 'S-1-1-0', 'S-1-5-11', 'S-1-5-32-545'
$rules = (Get-Acl $folder).GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier])
$open = $rules | Where-Object {
  $_.AccessControlType -eq 'Allow' -and $_.IdentityReference.Value -in $everyone -and
  ($_.FileSystemRights -band $write -band -bnot [Security.AccessControl.FileSystemRights]::Synchronize)
}
Expect 'only administrators can write in the folder' (!$open)
$brings = @(Get-ChildItem -Recurse -File $folder | ForEach-Object Name | Sort-Object)
Expect 'nothing but the program comes along' (($brings -join ' ') -eq 'LICENSE.txt uninstall.exe voxly-preview.exe')
Expect-Today 'installing'
Expect-Kept 'installing'

# The program itself needs a screen, so another one that runs stands in for it.
Copy-Item -Force "$env:SystemRoot\System32\PING.EXE" $program
$running = Start-Process -FilePath $program -ArgumentList '-n 600 127.0.0.1' -WindowStyle Hidden -PassThru
Remove-Item $shortcut
Expect 'an update works while the old version runs' ((Start-Setup $Newer '/S /UPDATE') -eq 0)
Expect 'the old version still runs' (!$running.HasExited)
Expect 'the new version is in its place' ((Get-Item $program).VersionInfo.FileDescription -eq 'Voxly Preview')
Expect 'Windows knows the new version' ((Get-ItemProperty $entry).DisplayVersion -eq '99.0.0')
Expect 'a shortcut that was removed stays away' (!(Test-Path $shortcut))
Expect-Today 'updating'
Expect-Kept 'updating'
Stop-Process -Id $running.Id
$running.WaitForExit()

Expect 'an older version is refused' ((Start-Setup $Installer '/S /UPDATE') -eq 2)
Expect 'the newer version stays' ((Get-ItemProperty $entry).DisplayVersion -eq '99.0.0')
Expect 'installing it again works' ((Start-Setup $Newer '/S') -eq 0)
Expect 'and brings the shortcut back' (Test-Path $shortcut)
Expect 'and leaves no old file' (!(Get-ChildItem $folder -Filter '*.old'))

New-Entry $links '(default)' 'URL:Voxly Preview'
New-Entry $notifications 'DisplayName' 'Voxly Preview'
Expect 'removing works' ((Start-Setup (Join-Path $folder 'uninstall.exe') '/S') -eq 0)
Expect-Removed
Expect 'its own entry for the links is gone' (!(Test-Path $links))
Expect-Today 'removing'
Expect-Kept 'removing'

Expect 'installing after that works' ((Start-Setup $Installer '/S') -eq 0)
New-Entry $links '(default)' 'URL:Another'
Expect 'removing works again' ((Start-Setup (Join-Path $folder 'uninstall.exe') '/S') -eq 0)
Expect-Removed
Expect "another program's entry for the links stays" ((Get-Item $links).GetValue('') -eq 'URL:Another')
