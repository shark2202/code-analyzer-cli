fn main() {
    if let Err(error) = code_analyzer::run_cli() {
        eprintln!("Error: {error:#}");
        std::process::exit(1);
    }
}
