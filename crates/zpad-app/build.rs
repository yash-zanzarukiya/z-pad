use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let icon_path = manifest_dir.join("..").join("..").join("assets").join("app-icon.ico");
    println!("cargo:rerun-if-changed={}", icon_path.display());

    let version = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.2.0".to_string());
    let mut parts = version.split('.').map(|p| {
        p.split(['-', '+'])
            .next()
            .and_then(|n| n.parse::<u32>().ok())
            .unwrap_or(0)
    });
    let major = parts.next().unwrap_or(0);
    let minor = parts.next().unwrap_or(0);
    let patch = parts.next().unwrap_or(0);

    let icon_rc = icon_path
        .canonicalize()
        .unwrap_or(icon_path)
        .to_string_lossy()
        .replace(r"\\?\", "")
        .replace('\\', "\\\\");

    let rc = format!(
        r#"1 ICON "{icon_rc}"

1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904B0"
        BEGIN
            VALUE "CompanyName", "Yash Zanzarukiya\0"
            VALUE "FileDescription", "Fast native note taker and single-file editor\0"
            VALUE "FileVersion", "{version}\0"
            VALUE "InternalName", "z-pad\0"
            VALUE "LegalCopyright", "Copyright (c) 2026 Yash Zanzarukiya\0"
            VALUE "OriginalFilename", "z-pad.exe\0"
            VALUE "ProductName", "Z Pad\0"
            VALUE "ProductVersion", "{version}\0"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x0409, 1200
    END
END
"#
    );

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let rc_path = out_dir.join("zpad.rc");
    fs::write(&rc_path, rc).expect("failed to write zpad.rc");

    embed_resource::compile(&rc_path, embed_resource::NONE)
        .manifest_required()
        .expect("failed to embed Windows icon and version resources");
}
