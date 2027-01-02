# Register for the current Windows user only. Chrome still requires an explicit Load unpacked.
param(
    [string]$Pilune = "$env:LOCALAPPDATA\Programs\Pilune\pilune.exe",
    [switch]$Remove
)
$ErrorActionPreference = "Stop"
$directory = Join-Path $env:LOCALAPPDATA 'Pilune\youtube'
$manifest = Join-Path $directory 'host.json'
$key = 'HKCU:\Software\Google\Chrome\NativeMessagingHosts\org.pilune.youtube'
if ((Test-Path -LiteralPath $key) -and (Get-Item -LiteralPath $key).GetValue('') -ne $manifest) {
    throw "A different native host is already registered."
}
if ($Remove) {
    if (Test-Path -LiteralPath $key) { Remove-Item -LiteralPath $key }
    return
}
$exe = (Get-Item -LiteralPath $Pilune).FullName
[void](New-Item -ItemType Directory -Path $directory -Force)
# Keep a separate executable so a Chrome connection cannot lock the taskbar during updates.
$hostExe = Join-Path $directory 'pilune-youtube.exe'
Copy-Item -LiteralPath $exe -Destination $hostExe -Force
$json = @{
    name = 'org.pilune.youtube'
    description = 'Pilune YouTube panel'
    path = $hostExe
    type = 'stdio'
    allowed_origins = @('chrome-extension://kdmfjcdlechkdpohcbgbpmbmfddclekh/')
} | ConvertTo-Json
[IO.File]::WriteAllText($manifest, $json, [Text.UTF8Encoding]::new($false))
if (!(Test-Path -LiteralPath $key)) { [void](New-Item -Path $key -Force) }
Set-Item -LiteralPath $key -Value $manifest
