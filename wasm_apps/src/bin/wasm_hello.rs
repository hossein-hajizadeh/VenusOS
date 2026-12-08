//! A WebAssembly program: prints, reads its arguments and the environment, and does some
//! arithmetic. "wasm_hello one two" on VenusOS (or "wasm wasm_hello.wasm one two").
use std::env;

fn main() {
    println!("Hello from WebAssembly on VenusOS!");
    let args: Vec<String> = env::args().collect();
    println!("my name is {}, arguments: {:?}", args[0], &args[1..]);
    println!(
        "PATH = {}",
        env::var("PATH").unwrap_or_else(|_| String::from("(not set)"))
    );
    let primes: Vec<u32> = (2..60).filter(|n| (2..*n).all(|d| n % d != 0)).collect();
    println!("primes below 60: {:?}", primes);
}
