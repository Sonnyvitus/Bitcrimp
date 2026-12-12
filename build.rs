fn main() {
    #[cfg(target_os = "windows")]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("assets/icons/icon.ico");
        res.set("ProductName", "Bitcrimp");
        res.set("FileDescription", "Bitcrimp Video Transcoder");
        if let Err(err) = res.compile() {
            println!("cargo:warning=winres konnte nicht eingebettet werden: {err}");
        }
    }
}
