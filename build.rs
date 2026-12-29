//! Embed `assets/app.ico` and VERSIONINFO into the Windows executable without
//! extra build-dependencies: invoke the Windows SDK resource compiler (`rc.exe`)
//! and pass the resulting `.res` straight to the linker.

use std::path::{Path, PathBuf};
use std::process::Command;

fn find_rc() -> Option<PathBuf> {
    let kits = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut candidates: Vec<PathBuf> = std::fs::read_dir(&kits)
        .ok()?
        .flatten()
        .map(|e| e.path().join("x64").join("rc.exe"))
        .filter(|p| p.is_file())
        .collect();
    candidates.sort();
    candidates.pop()
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/app.ico");

    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }

    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let manifest_dir = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let ico: &Path = &manifest_dir.join("assets").join("app.ico");
    // Forward slashes avoid RC backslash-escape rules in string literals.
    let ico_str = ico.display().to_string().replace('\\', "/");
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "1.0.2".into());
    let parts: Vec<u32> = version.split('.').filter_map(|p| p.parse().ok()).collect();
    let (a, b, c) = (parts.first().copied().unwrap_or(1), parts.get(1).copied().unwrap_or(0), parts.get(2).copied().unwrap_or(0));

    let rc_src = format!(
        "#pragma code_page(65001)\n\
         1 ICON \"{ico_str}\"\n\
         1 VERSIONINFO\n\
         FILEVERSION {a},{b},{c},0\nPRODUCTVERSION {a},{b},{c},0\n\
         FILEFLAGSMASK 0x3fL\nFILEFLAGS 0\n\
         FILEOS 0x40004L\nFILETYPE 0x1L\nFILESUBTYPE 0\n\
         BEGIN\n  BLOCK \"StringFileInfo\"\n  BEGIN\n    BLOCK \"040904B0\"\n    BEGIN\n\
         VALUE \"FileDescription\", \"OpenDisplay Win - Liquid Glass Control Center\"\n\
         VALUE \"FileVersion\", \"{a}.{b}.{c}.0\"\n\
         VALUE \"ProductName\", \"opendisplay-win\"\n\
         VALUE \"ProductVersion\", \"{a}.{b}.{c}.0\"\n\
         VALUE \"OriginalFilename\", \"opendisplay-win-gui.exe\"\n\
         END\n  END\n  BLOCK \"VarFileInfo\"\n  BEGIN\n    VALUE \"Translation\", 0x409, 1200\n  END\nEND\n"
    );

    let rc_path = out_dir.join("app.rc");
    std::fs::write(&rc_path, rc_src).expect("write generated app.rc");
    let res_path = out_dir.join("app.res");

    let rc = find_rc().expect("Windows SDK rc.exe not found under Windows Kits\\10\\bin");
    let status = Command::new(&rc)
        .arg("/nologo")
        .arg(format!("/fo{}", res_path.display()))
        .arg(&rc_path)
        .status()
        .expect("failed to run rc.exe");
    assert!(status.success(), "rc.exe failed with {status}");

    println!("cargo:rustc-link-arg={}", res_path.display());
}
