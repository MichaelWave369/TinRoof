#![forbid(unsafe_code)]
use std::{env, fs, io::{Read, Write}, process::ExitCode};
fn run() -> Result<(), String> {
    let args: Vec<_> = env::args().collect();
    if args.len() != 3 || !matches!(args[1].as_str(), "check" | "plan" | "emit-rust") { return Err("usage: tinc check|plan|emit-rust FILE.tin".into()); }
    let mut source = String::new();
    fs::File::open(&args[2]).map_err(|e| e.to_string())?.take(65537).read_to_string(&mut source).map_err(|e| e.to_string())?;
    let program = tinroof::parse(&source)?;
    // No CLI subcommand executes instructions or issues authority.
    if args[1] == "plan" {
        print!("{}", tinroof::runtime::lower(&program).canonical_text());
    } else if args[1] == "emit-rust" {
        std::io::stdout().lock().write_all(tinroof::forge::emit_rust(&program).as_bytes()).map_err(|e| e.to_string())?;
    } else {
        println!("syntax valid");
    }
    Ok(())
}
fn main() -> ExitCode {
    match run() { Ok(()) => ExitCode::SUCCESS, Err(e) => { eprintln!("{e}"); ExitCode::FAILURE } }
}
