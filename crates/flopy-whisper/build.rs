use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=native/CMakeLists.txt");
    println!("cargo:rerun-if-changed=native/flopy_whisper_shim.cpp");
    println!("cargo:rerun-if-changed=native/flopy_sherpa_shim.cpp");
    println!("cargo:rerun-if-changed=native/sherpa_c_api.h");

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let native_dir = manifest_dir.join("native");
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let build_dir = out_dir.join("whisper_cmake_build");
    let libs_dir = build_dir.join("flopy_libs");
    let target = env::var("TARGET").unwrap_or_default();

    let mut cfg = Command::new("cmake");
    cfg.arg("-S").arg(&native_dir).arg("-B").arg(&build_dir);

    if target.contains("android") {
        let ndk_dir = find_android_ndk().expect("Android NDK not found for flopy-whisper build");
        let toolchain = ndk_dir.join("build/cmake/android.toolchain.cmake");
        if !toolchain.is_file() {
            panic!("Missing android.toolchain.cmake at {}", toolchain.display());
        }

        if let Some(ninja) = find_ninja() {
            cfg.arg("-G").arg("Ninja");
            cfg.arg(format!("-DCMAKE_MAKE_PROGRAM={}", ninja.display()));
        } else if let Some(make) = find_ndk_make(&ndk_dir) {
            cfg.arg("-G").arg("Unix Makefiles");
            cfg.arg(format!("-DCMAKE_MAKE_PROGRAM={}", make.display()));
        }

        cfg.arg(format!("-DCMAKE_TOOLCHAIN_FILE={}", toolchain.display()))
            .arg("-DANDROID_ABI=arm64-v8a")
            .arg("-DANDROID_PLATFORM=android-26")
            .arg("-DANDROID_STL=c++_static")
            .arg("-DGGML_CPU_ARM_ARCH=armv8.2-a+fp16+dotprod")
            .arg("-DCMAKE_BUILD_TYPE=Release");

        run_cmd(cfg, "cmake configure (android)");

        let mut build = Command::new("cmake");
        build
            .arg("--build")
            .arg(&build_dir)
            .arg("--target")
            .arg("flopy_whisper_shim")
            .arg("--parallel")
            .arg("8");
        run_cmd(build, "cmake build (android)");

        println!("cargo:rustc-link-search=native={}", libs_dir.display());
        // Copy only libc++_static.a / libc++abi.a into libs_dir instead of adding the
        // unversioned NDK sysroot lib dir to rustc-link-search, which otherwise shadows
        // libc.so / libm.so / libdl.so with static libc.a / libm.a / libdl.a and crashes
        // in Bionic's __libc_shared_globals during dlopen.
        if let Some(cxx_lib_dir) = find_android_cxx_lib_dir(&ndk_dir) {
            for archive in ["libc++_static.a", "libc++abi.a"] {
                let src = cxx_lib_dir.join(archive);
                if src.is_file() {
                    let dst = libs_dir.join(archive);
                    std::fs::copy(&src, &dst).unwrap_or_else(|e| {
                        panic!("Failed to copy {} to {}: {e}", src.display(), dst.display())
                    });
                }
            }
        }

        println!("cargo:rustc-link-lib=static=flopy_whisper_shim");
        println!("cargo:rustc-link-lib=static=whisper");
        println!("cargo:rustc-link-lib=static=ggml");
        println!("cargo:rustc-link-lib=static=ggml-cpu");
        println!("cargo:rustc-link-lib=static=ggml-base");
        println!("cargo:rustc-link-lib=static=c++_static");
        println!("cargo:rustc-link-lib=static=c++abi");
        println!("cargo:rustc-link-lib=m");
        println!("cargo:rustc-link-lib=dl");
    } else if target.contains("windows-msvc") {
        cfg.arg("-A").arg("x64");
        run_cmd(cfg, "cmake configure (windows-msvc)");

        let mut build = Command::new("cmake");
        build
            .arg("--build")
            .arg(&build_dir)
            .arg("--config")
            .arg("Release")
            .arg("--target")
            .arg("flopy_whisper_shim")
            .arg("--parallel")
            .arg("8");
        run_cmd(build, "cmake build (windows-msvc)");

        println!("cargo:rustc-link-search=native={}", libs_dir.display());
        println!("cargo:rustc-link-lib=static=flopy_whisper_shim");
        println!("cargo:rustc-link-lib=static=whisper");
        println!("cargo:rustc-link-lib=static=ggml");
        println!("cargo:rustc-link-lib=static=ggml-cpu");
        println!("cargo:rustc-link-lib=static=ggml-base");
        println!("cargo:rustc-link-lib=advapi32");
    } else {
        cfg.arg("-DCMAKE_BUILD_TYPE=Release");
        run_cmd(cfg, "cmake configure (host)");

        let mut build = Command::new("cmake");
        build
            .arg("--build")
            .arg(&build_dir)
            .arg("--target")
            .arg("flopy_whisper_shim")
            .arg("--parallel")
            .arg("8");
        run_cmd(build, "cmake build (host)");

        println!("cargo:rustc-link-search=native={}", libs_dir.display());
        println!("cargo:rustc-link-lib=static=flopy_whisper_shim");
        println!("cargo:rustc-link-lib=static=whisper");
        println!("cargo:rustc-link-lib=static=ggml");
        println!("cargo:rustc-link-lib=static=ggml-cpu");
        println!("cargo:rustc-link-lib=static=ggml-base");
        println!("cargo:rustc-link-lib=stdc++");
    }
}

fn run_cmd(mut cmd: Command, label: &str) {
    let status = cmd
        .status()
        .unwrap_or_else(|e| panic!("Failed to spawn {label}: {e}"));
    if !status.success() {
        panic!("{label} failed with exit code {:?}", status.code());
    }
}

fn find_android_ndk() -> Option<PathBuf> {
    for key in ["ANDROID_NDK_HOME", "ANDROID_NDK_ROOT", "NDK_HOME"] {
        if let Ok(val) = env::var(key) {
            let p = PathBuf::from(val);
            if p.join("build/cmake/android.toolchain.cmake").is_file() {
                return Some(p);
            }
        }
    }
    if let Ok(cc) = env::var("CC_aarch64_linux_android") {
        let mut cur = PathBuf::from(cc);
        for _ in 0..8 {
            if cur.join("build/cmake/android.toolchain.cmake").is_file() {
                return Some(cur);
            }
            if !cur.pop() {
                break;
            }
        }
    }
    let sdk = env::var("ANDROID_HOME")
        .map(PathBuf::from)
        .ok()
        .or_else(|| {
            env::var("LOCALAPPDATA")
                .ok()
                .map(|l| PathBuf::from(l).join("Android/Sdk"))
        })?;
    let ndk_root = sdk.join("ndk");
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(ndk_root)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("build/cmake/android.toolchain.cmake").is_file())
        .collect();
    dirs.sort();
    dirs.pop()
}

fn find_android_cxx_lib_dir(ndk_dir: &Path) -> Option<PathBuf> {
    let prebuilt_root = ndk_dir.join("toolchains/llvm/prebuilt");
    let entries = std::fs::read_dir(prebuilt_root).ok()?;
    for entry in entries.flatten() {
        let candidate = entry.path().join("sysroot/usr/lib/aarch64-linux-android");
        if candidate.is_dir() {
            return Some(candidate);
        }
    }
    None
}

fn find_ninja() -> Option<PathBuf> {
    if let Ok(path_var) = env::var("PATH") {
        for dir in env::split_paths(&path_var) {
            let cand = dir.join("ninja.exe");
            if cand.is_file() {
                return Some(cand);
            }
            let unix = dir.join("ninja");
            if unix.is_file() {
                return Some(unix);
            }
        }
    }
    let vs_ninja = Path::new(
        r"C:\Program Files\Microsoft Visual Studio\2022\Community\Common7\IDE\CommonExtensions\Microsoft\CMake\Ninja\ninja.exe",
    );
    if vs_ninja.is_file() {
        return Some(vs_ninja.to_path_buf());
    }
    None
}

fn find_ndk_make(ndk_dir: &Path) -> Option<PathBuf> {
    let cand = ndk_dir.join("prebuilt/windows-x86_64/bin/make.exe");
    if cand.is_file() {
        Some(cand)
    } else {
        None
    }
}
