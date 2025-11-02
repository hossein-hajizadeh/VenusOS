use std::path::Path;

fn main() {
    let asm_files = ["src/arch/x86_64/gdt/gdt_flush.S"];

    for file in &asm_files {
        println!("cargo:rerun-if-changed={}", file);

        let filename = Path::new(file).file_name().unwrap().to_str().unwrap();

        cc::Build::new().file(file).flag("-m64").compile(filename);
    }
}
