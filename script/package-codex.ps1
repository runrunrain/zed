param([switch]$SkipBuild, [int]$Jobs = 12)
$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
function Get-VerifiedAsset($Name, $Url, $Sha256) {
    $path = Join-Path $root "target/$Name"
    if (!(Test-Path $path)) {
        curl.exe -fLsS --retry 3 $Url -o "$path.partial"
        if ($LASTEXITCODE) { throw "Download failed for $Name" }
        if ((Get-FileHash "$path.partial").Hash -ne $Sha256) { throw "Invalid download for $Name" }
        Move-Item -LiteralPath "$path.partial" -Destination $path
    }
    if ((Get-FileHash $path).Hash -ne $Sha256) { throw "Invalid cache for $Name" }
    return $path
}
try {
    $root = (Get-Location).Path
    $version = (Select-String -Path crates/zed/Cargo.toml -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
    $name = "Zed-Codex-Markdown-$version-windows-x64"
    if (!$SkipBuild) {
        $env:RELEASE_VERSION = $version
        $env:TEMP = $env:TMP = (New-Item -Force -ItemType Directory target/tmp).FullName
        $env:PROTOC = (Get-Command protoc.exe).Source
        $env:CMAKE_POLICY_VERSION_MINIMUM = '3.5'
        $env:CARGO_PROFILE_RELEASE_DEBUG = '0'
        $env:CARGO_PROFILE_RELEASE_LTO = 'false'
        $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '16'
        $env:CARGO_PROFILE_RELEASE_OPT_LEVEL = '2'
        cargo build --locked --release --target-dir target -p zed --bin zed -p cli --bin cli -j $Jobs
        if ($LASTEXITCODE) { throw 'Release build failed' }
    }
    $stage = (New-Item -ItemType Directory "target/package-$([guid]::NewGuid())").FullName
    foreach ($dir in 'bin','x64','examples/markdown','examples/xlsx','licenses') {
        New-Item -ItemType Directory "$stage/$dir" | Out-Null
    }
    Copy-Item target/release/zed.exe "$stage/Zed.exe"
    Copy-Item target/release/cli.exe "$stage/bin/zed.exe"
    Copy-Item README.md,CHANGELOG.md,LICENSE-AGPL,LICENSE-APACHE,LICENSE-GPL $stage
    Copy-Item crates/ui/locales/LICENSE "$stage/licenses/zed-loc.txt"
    Copy-Item examples/markdown/reading.md "$stage/examples/markdown"
    Copy-Item examples/xlsx/schedule.xlsx "$stage/examples/xlsx"
    Copy-Item legal/umya-spreadsheet.txt "$stage/licenses"
    $ags = 'https://raw.githubusercontent.com/GPUOpen-LibrariesAndSDKs/AGS_SDK/v6.3.0'
    Copy-Item (Get-VerifiedAsset amd_ags_x64.dll "$ags/ags_lib/lib/amd_ags_x64.dll" B27B070CA39DC37984FB3DDE0187515D36094E72CB881D7A99BD1055BEFD8DA2) $stage
    Copy-Item (Get-VerifiedAsset ags-license.txt "$ags/LICENSE.txt" 23A6E8FC35DE67D8C703134A6539736317438A5D9F90AB9CA9D04236EBF6AC81) "$stage/licenses"
    Copy-Item (Get-VerifiedAsset terminal-license.txt 'https://raw.githubusercontent.com/microsoft/terminal/v1.23.13503.0/LICENSE' 5D177F23ECFEB0EA8E050B6A5A16355E1AE9A0B286436CA8F83ED08B3795BE6B) "$stage/licenses"
    $conpty = Get-VerifiedAsset conpty.zip 'https://github.com/microsoft/terminal/releases/download/v1.23.13503.0/Microsoft.Windows.Console.ConPTY.1.23.251216003.nupkg' 119F8D06969703AA6530A236EB17DB33A7179A6BC35991E9076A7A63CABABFF7
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [IO.Compression.ZipFile]::OpenRead($conpty)
    try {
        [IO.Compression.ZipFileExtensions]::ExtractToFile($archive.GetEntry('runtimes/win-x64/native/conpty.dll'), "$stage/conpty.dll")
        [IO.Compression.ZipFileExtensions]::ExtractToFile($archive.GetEntry('build/native/runtimes/x64/OpenConsole.exe'), "$stage/x64/OpenConsole.exe")
    } finally { $archive.Dispose() }
    $outDir = (New-Item -ItemType Directory -Force dist).FullName
    $zip = "$outDir/$name.zip"
    [IO.Compression.ZipFile]::CreateFromDirectory($stage, "$stage.zip")
    Move-Item -LiteralPath "$stage.zip" -Destination $zip -Force
    "$((Get-FileHash $zip).Hash.ToLowerInvariant())  $name.zip" | Set-Content -Encoding ascii "$zip.sha256"
    Get-Item $zip,"$zip.sha256"
} finally { Pop-Location }
