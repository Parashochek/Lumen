use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/icon.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR missing"));
    let obj_path = out_dir.join("lumen_res.o");

    let windres_candidates = [
        r"C:\mingw64\bin\windres.exe",
        "windres.exe",
        "windres",
    ];

    for windres in windres_candidates {
        let status = Command::new(windres)
            .args(["assets/app.rc", "-O", "coff", "-o"])
            .arg(&obj_path)
            .status();

        if let Ok(st) = status {
            if st.success() {
                println!("cargo:rustc-link-arg-bins={}", obj_path.display());
                return;
            }
        }
    }

    println!("cargo:warning=windres.exe not found; exe icon resource not embedded");
}
