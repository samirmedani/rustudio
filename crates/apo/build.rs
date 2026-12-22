fn main() {
    rustudio_stamp::stamp(&rustudio_stamp::Stamp {
        description: "Rustudio audio effect",
        file: "rustudio_apo.dll",
        library: true,
        has_manifest: false,
    });
}
