//! What Windows shows for the program's file, and a check of what a release was given.

use std::{env, fs, path::Path};

/// Its names, so that they are not typed here again.
#[allow(dead_code)]
#[path = "../platform/src/identity.rs"]
mod identity;

use identity::{NAME, PROGRAM};

fn main() {
    let given = |name: &str| {
        println!("cargo:rerun-if-env-changed={name}");
        env::var(name).is_ok_and(|value| !value.trim().is_empty())
    };
    // Such a program would never hear of an update, and nobody would notice.
    if given("VOXLY_PREVIEW_UPDATE_ENDPOINT") != given("VOXLY_PREVIEW_UPDATE_KEY") {
        panic!(
            "VOXLY_PREVIEW_UPDATE_ENDPOINT and VOXLY_PREVIEW_UPDATE_KEY belong together: \
             set both, or neither for a program without updates"
        );
    }

    let icon = Path::new(env!("CARGO_MANIFEST_DIR")).join("../platform/voxly-preview.ico");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../platform/src/identity.rs");
    println!("cargo:rerun-if-changed={}", icon.display());
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let version = env!("CARGO_PKG_VERSION");
    let numbers = version.replace('.', ",");
    // GPUI takes the window's icon from number 1, and brings the manifest.
    let resources = format!(
        r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numbers},0
PRODUCTVERSION {numbers},0
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "FileDescription", "{NAME}"
      VALUE "ProductName", "{NAME}"
      VALUE "OriginalFilename", "{PROGRAM}"
      VALUE "FileVersion", "{version}"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 0x4B0
  END
END
"#,
        // A backslash has a meaning of its own there.
        icon = icon.display().to_string().replace('\\', "/"),
    );
    let file = Path::new(&env::var_os("OUT_DIR").unwrap()).join("voxly-preview.rc");
    fs::write(&file, resources).unwrap();
    embed_resource::compile(&file, embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
