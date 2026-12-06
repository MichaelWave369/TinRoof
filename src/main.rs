#![forbid(unsafe_code)]
use std::{env, fs, io::Read, process::ExitCode};
fn run() -> Result<(), String> {
    let args: Vec<_> = env::args().collect();
    if args.len() != 3 || !matches!(args[1].as_str(), "check" | "plan") { return Err("usage: tinc check|plan FILE.tin".into()); }
    let mut source = String::new();
    fs::File::open(&args[2]).map_err(|e| e.to_string())?.take(65537).read_to_string(&mut source).map_err(|e| e.to_string())?;
    let program = tinroof::parse(&source)?;
    // Neither CLI subcommand executes instructions or issues authority.
    if args[1] == "plan" {
        print!("{}", tinroof::runtime::lower(&program).canonical_text());
    } else {
        println!("syntax valid");
    }
    Ok(())
}
fn main() -> ExitCode {
    match run() { Ok(()) => ExitCode::SUCCESS, Err(e) => { eprintln!("{e}"); ExitCode::FAILURE } }
}
