//! Gives a program its icon, its version and its manifest. Called by the build scripts.

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::{env, fs};

/// What the « Details » tab of Windows shows, and what Task Manager calls the program.
pub struct Stamp {
    pub description: &'static str,
    /// File name once installed.
    pub file: &'static str,
    /// A library has neither icon nor manifest.
    pub library: bool,
    /// The program already gets a manifest from one of its libraries.
    pub has_manifest: bool,
}

/// Same scale as the screen the program is on, UTF-8 everywhere, Windows 10 and later.
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency><dependentAssembly>
    <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0"
      processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
  </dependentAssembly></dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
    <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
  </requestedPrivileges></security></trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application>
    <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
  </application></compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    <activeCodePage xmlns="http://schemas.microsoft.com/SMI/2019/WindowsSettings">UTF-8</activeCodePage>
    <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
  </windowsSettings></application>
</assembly>
"#;

pub fn stamp(stamp: &Stamp) {
    if env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    // Libraries come from Windows only: one planted next to the setup program would run with the
    // rights of an administrator.
    let kind = if stamp.library { "cdylib" } else { "bins" };
    println!("cargo:rustc-link-arg-{kind}=/DEPENDENTLOADFLAG:0x800");
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let icon = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/brand/rustudio.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    fs::write(out.join("manifest.xml"), MANIFEST).expect("the manifest");
    let source = out.join("stamp.rc");
    fs::write(&source, resource(stamp, &env::var("CARGO_PKG_VERSION").expect("a version"), &icon))
        .expect("the resources");
    embed_resource::compile(&source, embed_resource::NONE)
        .manifest_required()
        .expect("the resource compiler");
}

/// Resource file, in the language of the Windows resource compiler.
fn resource(stamp: &Stamp, version: &str, icon: &Path) -> String {
    let numbers: Vec<u16> = version
        .split(['.', '-', '+'])
        .map_while(|n| n.parse().ok())
        .chain(std::iter::repeat(0))
        .take(4)
        .collect();
    let numbers = numbers.iter().map(u16::to_string).collect::<Vec<_>>().join(",");
    let mut text = String::from("#pragma code_page(65001)\n");
    if !stamp.library {
        let icon = icon.display().to_string().replace('\\', "/");
        let _ = writeln!(text, "1 ICON \"{icon}\"");
        if !stamp.has_manifest {
            text.push_str("1 24 \"manifest.xml\"\n");
        }
    }
    let kind = if stamp.library { 2 } else { 1 };
    let _ = writeln!(
        text,
        "1 VERSIONINFO\nFILEVERSION {numbers}\nPRODUCTVERSION {numbers}\nFILEOS 0x40004\nFILETYPE {kind}\n\
         BEGIN\nBLOCK \"StringFileInfo\"\nBEGIN\nBLOCK \"040904B0\"\nBEGIN"
    );
    for (name, value) in [
        ("CompanyName", "Rustudio"),
        ("FileDescription", stamp.description),
        ("FileVersion", version),
        ("InternalName", stamp.file),
        ("LegalCopyright", "MIT License"),
        ("OriginalFilename", stamp.file),
        ("ProductName", "Rustudio"),
        ("ProductVersion", version),
    ] {
        let _ = writeln!(text, "VALUE \"{name}\", \"{value}\"");
    }
    text + "END\nEND\nBLOCK \"VarFileInfo\"\nBEGIN\nVALUE \"Translation\", 0x409, 1200\nEND\nEND\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_has_four_numbers() {
        let stamp = Stamp { description: "x", file: "x.exe", library: true, has_manifest: false };
        assert!(resource(&stamp, "7.1.0", Path::new("i.ico")).contains("FILEVERSION 7,1,0,0"));
        assert!(resource(&stamp, "7.1.0-beta.2", Path::new("i.ico")).contains("FILEVERSION 7,1,0,0"));
        assert!(!resource(&stamp, "7.1.0", Path::new("i.ico")).contains("ICON"));
    }
}
