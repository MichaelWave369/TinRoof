//! First Forge: deterministic Rust source emission for an effect-free candidate.
//! Compiling/running an emitted executable is a host operation, not authorization.
//! Only authority::verify_native can admit its bytes under an exact grant.

use crate::{Knowledge, Program, Receipt, Value};
use crate::runtime::{self, Instruction, Trace};
use std::fmt::Write;

/// The wire format is versioned and LF-delimited. Keys are sorted and all
/// values are validated ASCII tokens or canonical signed integers/booleans.
/// This representation is not a signed receipt or evidence of native execution.
pub(crate) fn candidate_text(receipt: &Receipt, trace: &Trace) -> String {
    let mut out = format!("TINROOF-NATIVE-CANDIDATE 1\nintent {}\nknowledge {}\n",
        receipt.intent, receipt.knowledge.len());
    for (key, value) in &receipt.knowledge {
        match value {
            Knowledge::Unknown => writeln!(out, "unknown {key}"),
            Knowledge::Recorded { value, evidence } =>
                writeln!(out, "record {key} {value} evidence {evidence}"),
            Knowledge::Typed { value, evidence } => match value {
                Value::Bool(v) => writeln!(out, "typed {key} bool {v} evidence {evidence}"),
                Value::Int(v) => writeln!(out, "typed {key} int {v} evidence {evidence}"),
                Value::Symbol(v) => writeln!(out, "typed {key} symbol {v} evidence {evidence}"),
            },
        }.expect("String write");
    }
    out.push_str(&trace.canonical_text());
    out
}

// Fixed native harness, independent of the interpreter. No TinRoof dependency,
// subprocess, file access, network, grant issuance, or arbitrary source fragments.
const PRELUDE: &str = r#"// TinRoof First Forge: untrusted candidate, NOT authority.
#![forbid(unsafe_code)]
#![allow(dead_code, unused_mut, unused_assignments)]
use std::{collections::BTreeMap, fmt::Write, io::Write as IoWrite};
enum Fact {
    Unknown,
    Recorded(&'static str, &'static str),
    Bool(bool, &'static str),
    Int(i64, &'static str),
    Symbol(&'static str, &'static str),
}
fn run(fuel: u32) -> Result<String, &'static str> {
"#;
const EPILOGUE: &str = r#"    let mut out = format!("TINROOF-NATIVE-CANDIDATE 1\nintent {}\nknowledge {}\n", intent, facts.len());
    for (key, fact) in facts {
        match fact {
            Fact::Unknown => writeln!(out, "unknown {key}"),
            Fact::Recorded(v, e) => writeln!(out, "record {key} {v} evidence {e}"),
            Fact::Bool(v, e) => writeln!(out, "typed {key} bool {v} evidence {e}"),
            Fact::Int(v, e) => writeln!(out, "typed {key} int {v} evidence {e}"),
            Fact::Symbol(v, e) => writeln!(out, "typed {key} symbol {v} evidence {e}"),
        }.expect("String write");
    }
    out.push_str(&trace);
    Ok(out)
}
fn main() -> std::process::ExitCode {
    let mut args = std::env::args_os().skip(1);
    let fuel = args.next().and_then(|s| s.into_string().ok()).and_then(|s| s.parse::<u32>().ok());
    if args.next().is_some() || fuel.is_none() {
        eprintln!("usage: native-candidate FUEL");
        return std::process::ExitCode::FAILURE;
    }
    match run(fuel.expect("checked fuel")) {
        Ok(out) => match std::io::stdout().lock().write_all(out.as_bytes()) {
            Ok(()) => std::process::ExitCode::SUCCESS,
            Err(_) => std::process::ExitCode::FAILURE,
        },
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}
"#;

/// Emit a standalone Rust 2021 executable with a straight-line native step per
/// validated instruction. User tokens are only quoted literals, never Rust
/// identifiers or raw code. No authority or host context is embedded.
pub fn emit_rust(program: &Program) -> String {
    let plan = runtime::lower(program);
    let mut out = PRELUDE.to_owned();
    writeln!(out, "    if fuel > {} {{ return Err(\"invalid fuel limit\"); }}", runtime::MAX_FUEL).unwrap();
    writeln!(out, "    if fuel < {} {{ return Err(\"fuel exhausted\"); }}", plan.instructions().len()).unwrap();
    out.push_str("    let mut facts: BTreeMap<&str, Fact> = BTreeMap::new();\n    let mut remaining = fuel;\n    let mut trace = format!(\"TINROOF-TRACE 1 fuel={}\\n\", fuel);\n");
    for (pc, op) in plan.instructions().iter().enumerate() {
        match op {
            Instruction::BindIntent(id) =>
                writeln!(out, "    let intent = {id:?};").unwrap(),
            // Requirements are recorded, not authorized by the pure kernel.
            Instruction::CheckRequirement(_) | Instruction::Declare { .. } => (),
            Instruction::WriteUnknown(key) =>
                writeln!(out, "    facts.insert({key:?}, Fact::Unknown);").unwrap(),
            Instruction::WriteFact { key, value, evidence } =>
                writeln!(out, "    facts.insert({key:?}, Fact::Recorded({value:?}, {evidence:?}));").unwrap(),
            Instruction::WriteTyped { key, value, evidence } => {
                let fact = match value {
                    Value::Bool(v) => format!("Fact::Bool({v}, {evidence:?})"),
                    Value::Int(v) => format!("Fact::Int({v}i64, {evidence:?})"),
                    Value::Symbol(v) => format!("Fact::Symbol({v:?}, {evidence:?})"),
                };
                writeln!(out, "    facts.insert({key:?}, {fact});").unwrap();
            }
        }
        writeln!(out, "    remaining -= 1;\n    writeln!(trace, \"{{}} {{}} {{}} {{}}\", {pc}, remaining, facts.len(), {:?}).expect(\"String write\");", op.text()).unwrap();
    }
    out.push_str(EPILOGUE);
    out
}
