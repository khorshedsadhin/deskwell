//! Puts the icon and the Windows manifest in the exe.

fn main() -> std::io::Result<()> {
    println!("cargo::rerun-if-changed=assets");
    winresource::WindowsResource::new()
        .set_icon("assets/deskwell.ico")
        .set_manifest_file("assets/app.manifest")
        .compile()
}
