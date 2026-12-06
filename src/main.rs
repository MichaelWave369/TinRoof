#![forbid(unsafe_code)]
use std::{collections::BTreeSet, env, fs, io::Read, process::ExitCode};
fn run() -> Result<(), String> {
    let args: Vec<_> = env::args().collect();
    if args.len() != 3 || args[1] != "check" { return Err("usage: tinc check FILE.tin".into()); }
    let mut source = String::new();
    fs::File::open(&args[2]).map_err(|e| e.to_string())?.take(65537).read_to_string(&mut source).map_err(|e| e.to_string())?;
    let program = tinroof::parse(&source)?;
    // CLI is syntax-only; execution requires a trusted embedding host.
    let _ = (program, BTreeSet::<String>::new());
    println!("syntax valid");
    Ok(())
}
fn main() -> ExitCode {
    match run() { Ok(()) => ExitCode::SUCCESS, Err(e) => { eprintln!("{e}"); ExitCode::FAILURE } }
}
