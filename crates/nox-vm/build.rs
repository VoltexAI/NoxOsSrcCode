use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=../../assets/branding/nox-logo.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let ico_path = manifest_dir.join("../../assets/branding/nox-logo.ico");
    if !ico_path.exists() {
        return;
    }

    // Copy icon into OUT_DIR so relative .rc path has no tricky backslashes
    let local_ico = out_dir.join("nox-logo.ico");
    let _ = fs::copy(&ico_path, &local_ico);

    let rc_path = out_dir.join("nox-vm.rc");
    let rc_content = "1 ICON \"nox-logo.ico\"\n";
    if fs::write(&rc_path, rc_content).is_err() {
        return;
    }

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "gnu" {
        let obj_path = out_dir.join("nox-vm-res.o");
        let status = Command::new("x86_64-w64-mingw32-windres")
            .current_dir(&out_dir)
            .args([
                "-i",
                "nox-vm.rc",
                "-O",
                "coff",
                "-o",
                obj_path.to_str().unwrap(),
            ])
            .status();
        if status.is_ok_and(|s| s.success()) {
            println!("cargo:rustc-link-arg={}", obj_path.display());
        }
    } else if target_env == "msvc" {
        let res_path = out_dir.join("nox-vm.res");
        let status = Command::new("rc.exe")
            .current_dir(&out_dir)
            .args(["/fo", res_path.to_str().unwrap(), "nox-vm.rc"])
            .status();
        if status.is_ok_and(|s| s.success()) {
            println!("cargo:rustc-link-arg={}", res_path.display());
        }
    }
}
