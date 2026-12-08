param(
    [ValidateSet("debug", "release")]
    [string]$Profile = "release"
)

$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent $PSScriptRoot
$sdkRoot = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { Join-Path $env:LOCALAPPDATA "Android\Sdk" }
$ndkDir = Get-ChildItem (Join-Path $sdkRoot "ndk") | Sort-Object Name -Descending | Select-Object -First 1
if (-not $ndkDir) {
    throw "Android NDK not found under $sdkRoot\ndk"
}

$ndkLlvm = Join-Path $ndkDir.FullName "toolchains\llvm\prebuilt\windows-x86_64"
$ndkUnix = $ndkLlvm -replace '\\', '/'
$clangVerDir = (Get-ChildItem (Join-Path $ndkLlvm "lib\clang") | Select-Object -First 1).FullName -replace '\\', '/'

$libclangDir = & python -c "import clang, os; print(os.path.join(os.path.dirname(clang.__file__), 'native'))"
if (-not (Test-Path (Join-Path $libclangDir "libclang.dll"))) {
    throw "libclang.dll not found at $libclangDir"
}

$env:CC_aarch64_linux_android = Join-Path $ndkLlvm "bin\aarch64-linux-android26-clang.cmd"
$env:CXX_aarch64_linux_android = Join-Path $ndkLlvm "bin\aarch64-linux-android26-clang++.cmd"
$env:AR_aarch64_linux_android = Join-Path $ndkLlvm "bin\llvm-ar.exe"
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = Join-Path $ndkLlvm "bin\aarch64-linux-android26-clang.cmd"
$env:LIBCLANG_PATH = $libclangDir
$env:CLANG_PATH = Join-Path $ndkLlvm "bin\clang.exe"
$env:BINDGEN_EXTRA_CLANG_ARGS_aarch64_linux_android = "--target=aarch64-linux-android26 --sysroot=$ndkUnix/sysroot -isystem $clangVerDir/include"
$pageFlag = "-C link-arg=-Wl,-z,max-page-size=16384"
$remapFlags = "--remap-path-prefix=$repoRoot=/flopytubem"
if ($env:USERPROFILE) {
    $remapFlags = "$remapFlags --remap-path-prefix=$($env:USERPROFILE)=/user"
}
if ($env:CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS) {
    if ($env:CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS -notmatch "max-page-size") {
        $env:CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS = "$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS $pageFlag"
    }
    if ($env:CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS -notmatch "remap-path-prefix") {
        $env:CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS = "$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS $remapFlags"
    }
} else {
    $env:CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS = "$pageFlag $remapFlags"
}

Push-Location $repoRoot
try {
    $args = @("build", "--target", "aarch64-linux-android", "-p", "flopy-android")
    if ($Profile -eq "release") {
        $args += "--release"
    }
    & cargo @args
    if ($LASTEXITCODE -ne 0) {
        throw "cargo build failed with exit code $LASTEXITCODE"
    }

    $soSrc = Join-Path $repoRoot "target\aarch64-linux-android\$Profile\libflopy_android.so"
    $jniOutDir = Join-Path $PSScriptRoot "app\src\main\jniLibs\arm64-v8a"
    New-Item -ItemType Directory -Force -Path $jniOutDir | Out-Null
    $soDst = Join-Path $jniOutDir "libflopy_android.so"
    Copy-Item -Force $soSrc $soDst

    $stripExe = Join-Path $ndkLlvm "bin\llvm-strip.exe"
    if (Test-Path $stripExe) {
        & $stripExe --strip-unneeded $soDst
    }
    Write-Host "Built $soDst ($([math]::Round((Get-Item $soDst).Length / 1MB, 2)) MB)"
} finally {
    Pop-Location
}
