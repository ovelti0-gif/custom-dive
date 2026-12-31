//! Icône et fiche du programme : le nom vient de buadive-core/src/brand.rs.
use std::path::{Path, PathBuf};

fn main() {
    let (source, brand) = ("../../assets/logo.png", "../buadive-core/src/brand.rs");
    println!("cargo:rerun-if-changed={source}");
    println!("cargo:rerun-if-changed={brand}");
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let logo = image::open(source).unwrap().thumbnail(256, 256).into_rgba8();
    std::fs::write(out.join("logo.rgba"), logo.as_raw()).unwrap();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") { return; }
    let ico = out.join("app.ico");
    logo.save(&ico).unwrap();
    let rc = out.join("app.rc");
    std::fs::write(&rc, resources(&ico, &std::fs::read_to_string(brand).unwrap())).unwrap();
    #[cfg(windows)]
    winresource::WindowsResource::new().set_resource_file(rc.to_str().unwrap()).compile().unwrap();
    // Compilation croisée depuis Linux.
    #[cfg(not(windows))]
    {
        let obj = out.join("app.res.o");
        let ok = std::process::Command::new("x86_64-w64-mingw32-windres").arg(&rc).args(["-O", "coff", "-o"]).arg(&obj).status().unwrap().success();
        assert!(ok, "windres");
        println!("cargo:rustc-link-arg-bins={}", obj.display());
    }
}

/// Ce que Windows affiche dans le Gestionnaire des tâches et les propriétés du fichier.
fn resources(ico: &Path, brand: &str) -> String {
    let quoted = |after: &str| brand.split_once(after).and_then(|(_, r)| r.split('"').nth(1)).unwrap().to_string();
    let (name, exe, version) = (quoted("macro_rules! product"), quoted("pub const EXE"), std::env::var("CARGO_PKG_VERSION").unwrap());
    let numbers = format!("{},0", version.split(['.', '-', '+']).take(3).collect::<Vec<_>>().join(","));
    let lines: String = [("FileDescription", &name), ("ProductName", &name), ("InternalName", &name), ("OriginalFilename", &exe), ("FileVersion", &version), ("ProductVersion", &version)]
        .iter().map(|(k, v)| format!("   VALUE \"{k}\", \"{v}\"\n")).collect();
    format!("1 ICON \"{}\"\n1 VERSIONINFO\nFILEVERSION {numbers}\nPRODUCTVERSION {numbers}\nBEGIN\n BLOCK \"StringFileInfo\"\n BEGIN\n  BLOCK \"040904b0\"\n  BEGIN\n{lines}  END\n END\n BLOCK \"VarFileInfo\"\n BEGIN\n  VALUE \"Translation\", 0x409, 1200\n END\nEND\n", ico.display().to_string().replace('\\', "/"))
}
