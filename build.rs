fn main() {
    slint_build::compile("ui/app.slint").expect("slint build failed");
    #[cfg(windows)]
    println!("cargo:rerun-if-changed=ui");
}
