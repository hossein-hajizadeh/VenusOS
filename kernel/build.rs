use std::path::Path;

fn main() {
    let asm_files = [
        "src/arch/x86_64/gdt/gdt_flush.S",
        "src/arch/x86_64/idt/idt_load.S",
        "src/arch/x86_64/interrupts/isr_stub.S",
        "src/arch/x86_64/idt/default_handler.S",
    ];

    for file in &asm_files {
        println!("cargo:rerun-if-changed={}", file);

        let filename = Path::new(file).file_name().unwrap().to_str().unwrap();

        cc::Build::new().file(file).flag("-m64").compile(filename);
    }

    println!(
        "cargo:rerun-if-changed=../examples/rust-no-std/target/x86_64-unknown-none/release/welcome"
    );
}
