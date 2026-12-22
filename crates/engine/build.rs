fn main() {
    rustudio_stamp::stamp(&rustudio_stamp::Stamp {
        description: "Rustudio service",
        file: "rustudio-engine.exe",
        library: false,
        has_manifest: false,
    });
}
