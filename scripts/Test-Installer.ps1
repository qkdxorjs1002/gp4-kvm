[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [string]$Installer,
    [Parameter(Mandatory)]
    [string]$Binary
)

$ErrorActionPreference = 'Stop'
$installerPath = (Get-Item -LiteralPath $Installer).FullName
$expectedHash = (Get-FileHash -LiteralPath $Binary).Hash
$root = Split-Path -Parent $PSScriptRoot
$installDirectory = Join-Path $root ("target\Pocket 4 KVM test " + [guid]::NewGuid().ToString('N'))
$shortcutPath = Join-Path ([Environment]::GetFolderPath('Programs')) 'Pocket 4 KVM.lnk'
$uninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{A43A6400-CEA6-4F27-8D95-D1F4BD367D7C}_is1'
$executable = Join-Path $installDirectory 'gp4-kvm.exe'
$uninstaller = Join-Path $installDirectory 'unins000.exe'
$silentArgs = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART')

if ((Test-Path -LiteralPath $uninstallKey) -or (Test-Path -LiteralPath $shortcutPath)) {
    throw 'Pocket 4 KVM already has an install entry or shortcut for this user.'
}

try {
    $setupArgs = $silentArgs + @('/SP-', '/LANG=ko', "/DIR=`"$installDirectory`"")
    $setup = Start-Process -FilePath $installerPath -ArgumentList $setupArgs -WindowStyle Hidden -Wait -PassThru
    if ($setup.ExitCode -ne 0) {
        throw "Setup exited with code $($setup.ExitCode)."
    }
    if ((Get-FileHash -LiteralPath $executable).Hash -cne $expectedHash) {
        throw 'Installed executable differs from the release build.'
    }
    foreach ($path in @($shortcutPath, $uninstallKey, (Join-Path $installDirectory 'Third-Party\INDEX.txt'))) {
        if (-not (Test-Path -LiteralPath $path)) {
            throw "Missing installation entry: $path"
        }
    }
    $shell = New-Object -ComObject WScript.Shell
    if ($shell.CreateShortcut($shortcutPath).TargetPath -ne $executable) {
        throw 'The Start menu shortcut does not target the installed executable.'
    }
    $probe = Start-Process -FilePath $executable -ArgumentList '--list' -WindowStyle Hidden -Wait -PassThru
    if ($probe.ExitCode -ne 0) {
        throw "Installed executable --list exited with code $($probe.ExitCode)."
    }
} finally {
    if (Test-Path -LiteralPath $uninstaller) {
        $remove = Start-Process -FilePath $uninstaller -ArgumentList $silentArgs -WindowStyle Hidden -Wait -PassThru
        if ($remove.ExitCode -ne 0) {
            throw "Uninstaller exited with code $($remove.ExitCode)."
        }
    }
}
foreach ($path in $executable, $shortcutPath, $uninstallKey) {
    if (Test-Path -LiteralPath $path) {
        throw "Uninstaller left an installation entry: $path"
    }
}
'Setup verified: matching executable, device listing, Start menu shortcut, and uninstall.'
