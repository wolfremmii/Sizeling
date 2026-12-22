# Builds the archive for a release: .\build.ps1  (requires Rust)
# Output: dist\sizeling-<version>-win64.zip with sizeling.exe and the licenses
$ErrorActionPreference = 'Stop'
Set-Location -LiteralPath $PSScriptRoot
$target = 'x86_64-pc-windows-msvc'

# The compiler writes the paths of source files into the program, and they contain the user name.
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$flags = "'--remap-path-prefix=$cargoHome=cargo', '--remap-path-prefix=$PSScriptRoot=sizeling'"
cargo build --release --locked --config "target.$target.rustflags=[$flags]"
if ($LASTEXITCODE -ne 0) { Write-Host 'Build failed' -ForegroundColor Red; exit 1 }
$bytes = [IO.File]::ReadAllBytes((Join-Path $PSScriptRoot 'target\release\sizeling.exe'))
foreach ($encoding in [Text.Encoding]::UTF8, [Text.Encoding]::Unicode) {
    if ($encoding.GetString($bytes).Contains($env:USERPROFILE)) {
        Write-Host "The program contains the path $env:USERPROFILE" -ForegroundColor Red
        exit 1
    }
}

$version = (Select-String -Path Cargo.toml -Pattern '^version = "([\d.]+)"').Matches[0].Groups[1].Value
$folder = "dist\sizeling-$version"
if (Test-Path $folder) { Remove-Item $folder -Recurse -Force }
New-Item -ItemType Directory -Force $folder | Out-Null
Copy-Item target\release\sizeling.exe, LICENSE $folder

# The libraries are built into the program, and their licenses ask to be passed on with it.
$sources = Join-Path $cargoHome 'registry\src'
$libraries = cargo tree --locked --edges normal --target $target --prefix none --format '{p}|{l}' |
    Where-Object { $_ -match '^(\S+) v(\S+).*\|(.*?)( \(\*\))?$' -and $Matches[1] -ne 'sizeling' } |
    ForEach-Object { [pscustomobject]@{ Name = $Matches[1]; Version = $Matches[2]; License = $Matches[3] } } |
    Sort-Object Name, Version -Unique
$text = @('Sizeling includes these libraries.', '')
$missing = @()
foreach ($library in $libraries) {
    $files = Get-ChildItem "$sources\*\$($library.Name)-$($library.Version)\*" -File |
        Where-Object { $_.Name -match '^(LICEN[CS]E|COPYING|UNLICENSE)' }
    $mit = $files | Where-Object { $_.Name -match 'MIT' }
    # "MIT OR Apache-2.0" leaves the choice to us, "MIT AND ..." needs every license.
    if ($mit -and $library.License -notmatch ' AND ') { $files = $mit }
    # Some libraries leave these files out, so they are kept in the folder "licenses".
    $kept = switch -Regex ($library.Name) {
        '^(egui|eframe|ecolor|emath|epaint)' { 'egui.txt' }
        '^accesskit_winit$' { 'accesskit-Apache-2.0.txt', 'accesskit-Chromium.txt' }
        '^accesskit' { 'accesskit-MIT.txt', 'accesskit-Chromium.txt' }
        '^profiling$' { 'profiling.txt' }
    }
    if (-not $files -and $kept) { $files = @($kept | ForEach-Object { Get-Item "licenses\$_" }) }
    # Fonts inside of a library have licenses of their own.
    $files = @($files) + @(Get-ChildItem "$sources\*\$($library.Name)-$($library.Version)\fonts\*.txt") |
        Where-Object { $_ }
    if (-not $files) { $missing += $library.Name }
    $text += ('=' * 78), "$($library.Name) $($library.Version), $($library.License)", ('=' * 78), ''
    foreach ($file in $files) { $text += [IO.File]::ReadAllText($file.FullName).Trim(), '' }
}
[IO.File]::WriteAllLines((Join-Path $PSScriptRoot "$folder\THIRD-PARTY-LICENSES.txt"), [string[]]$text)
if ($missing) {
    Write-Host "No license file in: $($missing -join ', ')" -ForegroundColor Red
    exit 1
}

$zip = "$folder-win64.zip"
if (Test-Path $zip) { Remove-Item $zip }
Compress-Archive -Path $folder -DestinationPath $zip
$size = [math]::Round((Get-Item $zip).Length / 1MB, 1)
Write-Host "Done: $zip ($size MB, $(@($libraries).Count) libraries)" -ForegroundColor Green
Write-Host "SHA-256: $((Get-FileHash $zip).Hash.ToLower())"
