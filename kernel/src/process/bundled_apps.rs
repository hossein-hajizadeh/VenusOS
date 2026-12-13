/// Bundled user applications that are shipped inside the kernel image.
///
/// The welcome app ELF is compiled ahead of the kernel build and embedded here
/// so the shell can spawn it on demand.
pub const WELCOME_APP_ELF: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../examples/rust-no-std/target/x86_64-unknown-none/release/welcome"
));
