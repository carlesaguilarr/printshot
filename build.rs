fn main() {
    println!("cargo:rerun-if-changed=assets/printshot.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        let mut res = winresource::WindowsResource::new();
        res.set_icon_with_id("assets/printshot.ico", "1");
        if let Err(e) = res.compile() {
            panic!("winresource failed: {e}");
        }
    }
}
