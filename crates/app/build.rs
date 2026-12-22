fn main() {
    rustudio_stamp::stamp(&rustudio_stamp::Stamp {
        description: "Rustudio",
        file: "Rustudio.exe",
        library: false,
        // From GPUI.
        has_manifest: true,
    });
}
