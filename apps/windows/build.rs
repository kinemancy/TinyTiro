fn main() {
    #[cfg(windows)]
    {
        slint_build::compile("../desktop/ui/app.slint")
            .expect("compile ../desktop/ui/app.slint");
    }
}
