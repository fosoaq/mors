//! Puts Mors' icon into the Windows programs, as icon resource 1: Explorer and the taskbar show
//! it, and GPUI gives it to the window (`load_icon` in gpui's Windows platform).

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon/mors.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let dir = std::env::var("CARGO_MANIFEST_DIR").expect("cargo sets it");
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon(&format!("{dir}/assets/icon/mors.ico"));
    resource.set("ProductName", "Mors");
    resource.set("FileDescription", "Mors");
    if let Err(e) = resource.compile() {
        // On Windows (where releases are built) a program without its icon is a failure; a check
        // from another system may have no resource compiler.
        if cfg!(windows) {
            panic!("the icon did not go in: {e}");
        }
        println!("cargo:warning=built without the icon: {e}");
    }
}
