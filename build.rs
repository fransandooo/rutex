//! Gives rutex.exe its icon. Nothing to do on the other systems.

fn main() {
    println!("cargo:rerun-if-changed=data/rutex.ico");
    #[cfg(windows)]
    winresource::WindowsResource::new().set_icon("data/rutex.ico").compile().expect("could not add the icon");
}
