use set_encoding_playground::{
    prefix_code::GammaCode,
    strategy::{FlipCodingStrategy, Strategy},
};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let nums: Vec<u32> = args[1..].iter().map(|s| s.parse().unwrap()).collect();

    let strategy = FlipCodingStrategy(GammaCode);

    println!("Original: {:?}", nums);

    let encoded = strategy.encode(&nums);
    println!("Encoded size: {} bytes, bits: {:?}", encoded.len(), encoded);

    let decoded = strategy.decode(&encoded);
    println!("Decoded: {:?}", decoded);

    if nums == decoded {
        println!("✓ Round-trip successful!");
    } else {
        println!("✗ Round-trip FAILED!");
        println!("  Expected: {:?}", nums);
        println!("  Got:      {:?}", decoded);
        std::process::exit(1);
    }
}
