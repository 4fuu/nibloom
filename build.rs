fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/icon.ico");
        winresource::WindowsResource::new()
            .set("ProductName", "Nibloom")
            .set("FileDescription", "Nibloom")
            .set_icon("assets/icon.ico")
            .compile()
            .expect("embed the application icon in the Windows executable");
    }
}
