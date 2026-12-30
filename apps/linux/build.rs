fn main() {
    #[cfg(target_os = "linux")]
    {
        slint_build::compile("../desktop/ui/app.slint")
            .expect("compile ../desktop/ui/app.slint");
    }
}
