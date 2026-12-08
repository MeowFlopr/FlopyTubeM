param(
    [switch]$SkipDesktop,
    [switch]$SkipAndroid
)

$ErrorActionPreference = "Stop"

$wsRoot = (Resolve-Path (Join-Path $PSScriptRoot "..")).Path
$manifest = Join-Path $wsRoot "Cargo.toml"
$metadata = cargo metadata --manifest-path $manifest --format-version 1 --no-deps --locked | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$version = ($metadata.packages | Where-Object name -eq "flopytubem-desktop").version
$distRoot = Join-Path $wsRoot "dist"
New-Item -ItemType Directory -Force -Path $distRoot | Out-Null

$builtAssets = New-Object System.Collections.Generic.List[string]

if (-not $SkipDesktop) {
    $desktopDir = Join-Path $wsRoot "desktop"
    Write-Host "[INFO] Building desktop frontend (Vite)..."
    Push-Location $desktopDir
    try {
        & npm run build
        if ($LASTEXITCODE -ne 0) { throw "npm run build failed with exit code $LASTEXITCODE" }
    } finally {
        Pop-Location
    }

    $prevRustFlags = $env:RUSTFLAGS
    $remapFlags = "--remap-path-prefix=$wsRoot=/flopytubem"
    if ($env:USERPROFILE) {
        $remapFlags = "$remapFlags --remap-path-prefix=$($env:USERPROFILE)=/user"
    }
    $env:RUSTFLAGS = if ($prevRustFlags) { "$prevRustFlags $remapFlags" } else { $remapFlags }

    $exeSrc = Join-Path $metadata.target_directory "release\flopytubem-desktop.exe"
    $releaseDir = Split-Path -Parent $exeSrc
    Get-ChildItem -Path $releaseDir -Filter "flopytubem-desktop.exe.old.*" -ErrorAction SilentlyContinue | ForEach-Object {
        Remove-Item -Force $_.FullName -ErrorAction SilentlyContinue
    }
    if (Test-Path $exeSrc) {
        try {
            $fs = [IO.File]::Open($exeSrc, [IO.FileMode]::Open, [IO.FileAccess]::ReadWrite, [IO.FileShare]::None)
            $fs.Close()
        } catch {
            $stamp = Get-Date -Format "yyyyMMddHHmmssfff"
            $stale = "$exeSrc.old.$stamp"
            Move-Item -Force $exeSrc $stale
            Write-Host "[INFO] Moved locked running binary aside to $stale"
        }
    }

    try {
        Write-Host "[INFO] Building desktop Tauri binary (custom-protocol)..."
        & cargo build --manifest-path $manifest --release --locked -p flopytubem-desktop --features custom-protocol
        if ($LASTEXITCODE -ne 0) { throw "cargo build desktop failed with exit code $LASTEXITCODE" }
    } finally {
        $env:RUSTFLAGS = $prevRustFlags
    }

    if (-not (Test-Path $exeSrc)) {
        throw "Expected desktop binary at $exeSrc"
    }

    $stageDir = Join-Path $distRoot "FlopyTubeM-windows-x86_64"
    if (Test-Path $stageDir) {
        Remove-Item -LiteralPath $stageDir -Recurse -Force
    }
    New-Item -ItemType Directory -Force -Path $stageDir | Out-Null

    Copy-Item -Force $exeSrc (Join-Path $stageDir "FlopyTubeM.exe")
    foreach ($doc in @("LICENSE", "README.md", "README.ru.md")) {
        $docSrc = Join-Path $wsRoot $doc
        if (Test-Path $docSrc) {
            Copy-Item -Force $docSrc (Join-Path $stageDir $doc)
        }
    }

    $zipName = "FlopyTubeM-v$version-windows-x86_64.zip"
    $zipPath = Join-Path $distRoot $zipName
    if (Test-Path $zipPath) {
        Remove-Item -Force $zipPath
    }
    Compress-Archive -Path (Join-Path $stageDir "*") -DestinationPath $zipPath -CompressionLevel Optimal
    $builtAssets.Add($zipPath)
    Write-Host "[OK] Desktop bundle ready: $zipPath"
}

if (-not $SkipAndroid) {
    $androidDir = Join-Path $wsRoot "android"
    if (-not $env:JAVA_HOME -or -not (Test-Path (Join-Path $env:JAVA_HOME "bin\java.exe"))) {
        $jdkCandidates = @(
            "C:\Program Files\Java\jdk-21",
            "C:\Program Files\Android\Android Studio\jbr"
        ) + (Get-ChildItem "C:\Program Files\Java\jdk-21*" -Directory -ErrorAction SilentlyContinue | Select-Object -ExpandProperty FullName)
        $pickedJdk = $jdkCandidates | Where-Object { $_ -and (Test-Path (Join-Path $_ "bin\java.exe")) } | Select-Object -First 1
        if ($pickedJdk) {
            $env:JAVA_HOME = $pickedJdk
            Write-Host "[INFO] Using JAVA_HOME=$pickedJdk"
        }
    }
    Write-Host "[INFO] Building Android Rust library (arm64-v8a)..."
    & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $androidDir "build-rust.ps1") -Profile release
    if ($LASTEXITCODE -ne 0) { throw "build-rust.ps1 failed with exit code $LASTEXITCODE" }

    Write-Host "[INFO] Building Android release APK..."
    Push-Location $androidDir
    try {
        & gradle assembleRelease --no-daemon
        if ($LASTEXITCODE -ne 0) { throw "gradle assembleRelease failed with exit code $LASTEXITCODE" }
    } finally {
        Pop-Location
    }

    $apkSrc = Join-Path $androidDir "app\build\outputs\apk\release\app-release.apk"
    if (-not (Test-Path $apkSrc)) {
        throw "Expected APK at $apkSrc"
    }
    $apkName = "FlopyTubeM-v$version-android-arm64.apk"
    $apkDst = Join-Path $distRoot $apkName
    Copy-Item -Force $apkSrc $apkDst
    $builtAssets.Add($apkDst)
    Write-Host "[OK] Android APK ready: $apkDst"
}

if ($builtAssets.Count -gt 0) {
    $sumsPath = Join-Path $distRoot "SHA256SUMS.txt"
    $lines = foreach ($asset in $builtAssets) {
        $hash = (Get-FileHash -LiteralPath $asset -Algorithm SHA256).Hash.ToLowerInvariant()
        $name = [IO.Path]::GetFileName($asset)
        "$hash  $name"
    }
    [IO.File]::WriteAllLines($sumsPath, $lines)
    Write-Host "[OK] Checksums written to $sumsPath"
}
