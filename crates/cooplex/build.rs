//! Значок и название для cooplex.exe.

fn main() {
    // Без этого игра попросила бы у чужого компьютера VCRUNTIME140.dll.
    static_vcruntime::metabuild();
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_WINDOWS").is_ok() {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("assets/icon.ico");
        r.set("ProductName", "WinPlex HD — на двоих");
        r.set("FileDescription", "WinPlex HD — на двоих");
        if let Err(e) = r.compile() {
            // Без значка игра работает так же — не повод останавливать сборку.
            println!("cargo:warning=значок не добавлен: {e}");
        }
    }
}
