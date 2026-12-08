[CmdletBinding()]
param(
    [Parameter(Mandatory)]
    [ValidateSet('Disconnected', 'HdmiOnly', 'UsbOnly', 'HdmiAndUsb')]
    [string]$Connection,

    [Parameter(Mandatory)]
    [ValidateSet('Pocket4', 'Target')]
    [string]$Computer,

    [string]$OutputDirectory = (Join-Path $PSScriptRoot '..\.lab'),
    [string]$OfficialPackage
)

$ErrorActionPreference = 'Stop'
$capture = Join-Path $OutputDirectory "$((Get-Date).ToString('yyyyMMdd-HHmmss-fff'))-$Computer-$Connection"
$folder = New-Item -ItemType Directory -Path $capture
$snapshot = Join-Path $folder.FullName 'devices.txt'
$deviceList = & pnputil.exe /enum-devices /connected /deviceids
if ($LASTEXITCODE -ne 0) { throw "PnPUtil failed with exit code $LASTEXITCODE" }
$deviceList | Set-Content -LiteralPath $snapshot -Encoding UTF8

$bios = Get-ItemProperty -LiteralPath 'HKLM:\HARDWARE\DESCRIPTION\System\BIOS'
$os = Get-ItemProperty -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
$record = [ordered]@{
    capturedAt = (Get-Date).ToString('o')
    computer = $Computer
    connection = $Connection
    manufacturer = $bios.SystemManufacturer
    model = $bios.SystemProductName
    windowsVersion = $os.DisplayVersion
    windowsBuild = "$($os.CurrentBuildNumber).$($os.UBR)"
}

if ($OfficialPackage) {
    $package = Get-Item -LiteralPath $OfficialPackage
    $signature = Get-AuthenticodeSignature -LiteralPath $package.FullName
    $record.package = [ordered]@{
        name = $package.Name
        fileVersion = $package.VersionInfo.FileVersion
        sha256 = (Get-FileHash -LiteralPath $package.FullName -Algorithm SHA256).Hash
        signatureStatus = $signature.Status.ToString()
        signer = $signature.SignerCertificate.Subject
    }
}

$record | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $folder.FullName 'snapshot.json') -Encoding UTF8
$folder.FullName
