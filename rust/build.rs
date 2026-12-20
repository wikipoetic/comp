//! Gives the Windows exe comp's icon and name.
fn main() {
    println!("cargo:rerun-if-changed=comp.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("comp.ico").set("ProductName", "comp").set("FileDescription", "comp");
        res.compile().expect("exe icon");
    }
}
