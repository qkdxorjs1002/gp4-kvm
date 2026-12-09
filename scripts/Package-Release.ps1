[CmdletBinding()]
param(
    [string]$Binary,
    [string]$OutputDirectory,
    [string]$Tag,
    [string]$InstallerCompiler
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
if (-not $Binary) { $Binary = Join-Path $root 'target\release\gp4-kvm.exe' }
if (-not $OutputDirectory) { $OutputDirectory = Join-Path $root 'target\dist' }
$manifest = Join-Path $root 'Cargo.toml'
$versionMatch = [regex]::Match((Get-Content -LiteralPath $manifest -Raw), '(?m)^version\s*=\s*"([0-9]+\.[0-9]+\.[0-9]+)"\s*$')
if (-not $versionMatch.Success) {
    throw 'Cargo.toml must specify a numeric release version.'
}
$version = $versionMatch.Groups[1].Value
if ($Tag -and $Tag -cne $version) {
    throw "Tag '$Tag' does not match package version '$version'."
}

$exe = Get-Item -LiteralPath $Binary
if ($exe.PSIsContainer -or $exe.Name -cne 'gp4-kvm.exe') {
    throw 'Expected a built gp4-kvm.exe.'
}

$hostLine = rustc -vV | Where-Object { $_ -like 'host: *' }
if ($LASTEXITCODE -ne 0 -or $hostLine -notlike 'host: x86_64-pc-windows-*') {
    throw 'Packaging requires an x64 Windows Rust toolchain.'
}
$target = $hostLine.Substring('host: '.Length)
$metadataJson = cargo metadata --manifest-path $manifest --format-version 1 --locked --filter-platform $target
if ($LASTEXITCODE -ne 0) {
    throw 'Could not resolve the locked dependency notices.'
}
$metadata = $metadataJson | Out-String | ConvertFrom-Json

$out = [IO.Directory]::CreateDirectory($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory))
$zipName = "gp4-kvm-$version-windows-x64.zip"
$zip = Join-Path $out.FullName $zipName
$pending = Join-Path $out.FullName ([guid]::NewGuid().ToString() + '.zip')
$assets = @($zip)
$installerStage = $null
Add-Type -AssemblyName System.IO.Compression.FileSystem
Add-Type -AssemblyName System.IO.Compression

try {
    $archive = [IO.Compression.ZipFile]::Open($pending, [IO.Compression.ZipArchiveMode]::Create)
    try {
        $files = @{
            'gp4-kvm.exe' = $exe.FullName
            'Quick-Start.md' = (Join-Path $root 'docs\getting-started.md')
        }
        $noticeIndex = @('Third-party dependencies for Pocket 4 KVM', '')
        foreach ($package in ($metadata.packages | Where-Object { $_.source } | Sort-Object name, version)) {
            $crate = "$($package.name)-$($package.version)"
            $crateRoot = Split-Path -Parent $package.manifest_path
            $notices = @(Get-ChildItem -LiteralPath $crateRoot -File | Where-Object {
                $_.Name -match '^(LICENSE|LICENCE|COPYING|NOTICE|COPYRIGHT|OFL|UNLICENSE|AUTHORS)([._-].*)?$'
            } | ForEach-Object Name)
            if ($package.license_file) {
                $notices += $package.license_file
            }
            if ($package.name -eq 'epaint_default_fonts') {
                $notices += Get-ChildItem -LiteralPath (Join-Path $crateRoot 'fonts') -File |
                    Where-Object { $_.Extension -in '.txt', '.md' } |
                    ForEach-Object { "fonts/$($_.Name)" }
            }
            foreach ($notice in ($notices | Sort-Object -Unique)) {
                $files["Third-Party/$crate/$($notice.Replace('\', '/'))"] = Join-Path $crateRoot $notice
            }
            $noticeIndex += "$crate | $($package.license) | https://crates.io/crates/$($package.name)/$($package.version)"
        }
        foreach ($entry in ($files.Keys | Sort-Object)) {
            [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $files[$entry], $entry)
        }
        $index = [IO.StreamWriter]::new($archive.CreateEntry('Third-Party/INDEX.txt').Open())
        try {
            $noticeIndex | ForEach-Object { $index.WriteLine($_) }
        } finally {
            $index.Dispose()
        }
    } finally {
        $archive.Dispose()
    }
    if ($InstallerCompiler) {
        $compiler = (Get-Item -LiteralPath $InstallerCompiler).FullName
        $installerStage = [IO.Directory]::CreateDirectory((Join-Path $out.FullName ("setup-" + [guid]::NewGuid().ToString('N'))))
        $payload = Join-Path $installerStage.FullName 'payload'
        [IO.Compression.ZipFile]::ExtractToDirectory($pending, $payload)
        $definition = Join-Path $PSScriptRoot 'Pocket4Kvm.iss'
        $installerName = "gp4-kvm-$version-windows-x64-setup.exe"
        & $compiler "/DAppVersion=$version" "/DPayloadDirectory=$payload" "/O$($installerStage.FullName)" $definition
        if ($LASTEXITCODE -ne 0) {
            throw "Inno Setup failed with exit code $LASTEXITCODE."
        }
        $installer = Join-Path $out.FullName $installerName
        Move-Item -LiteralPath (Join-Path $installerStage.FullName $installerName) -Destination $installer -Force
        $assets += $installer
    }
    Move-Item -LiteralPath $pending -Destination $zip -Force
} finally {
    if (Test-Path -LiteralPath $pending) {
        Remove-Item -LiteralPath $pending
    }
    if ($installerStage) {
        $stagingPath = (Resolve-Path -LiteralPath $installerStage.FullName).ProviderPath
        if ((Split-Path -Parent $stagingPath) -ne (Resolve-Path -LiteralPath $out.FullName).ProviderPath) {
            throw 'Installer staging is outside the release output directory.'
        }
        Remove-Item -LiteralPath $stagingPath -Recurse
    }
}

$checksum = Join-Path $out.FullName 'SHA256SUMS.txt'
$sums = foreach ($asset in $assets) {
    $hash = (Get-FileHash -LiteralPath $asset -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $(Split-Path -Leaf $asset)"
}
Set-Content -LiteralPath $checksum -Value $sums -Encoding Ascii
Get-Item -LiteralPath ($assets + $checksum)
