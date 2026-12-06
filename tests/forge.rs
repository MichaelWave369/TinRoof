use std::{fs, path::PathBuf, process::{Command, Output}, sync::atomic::{AtomicU64, Ordering}};
use tinroof::{parse, Program};
use tinroof::authority::{execute_traced, verify_native, Denial, Grant, GrantSpec, GrantState, Scope};
use tinroof::forge::emit_rust;
use tinroof::runtime::MAX_FUEL;

const SOURCE: &str = include_str!("../examples/forge.tin");
const FUEL: u32 = 13;
const GOLDEN: &str = concat!(
    "TINROOF-NATIVE-CANDIDATE 1\n",
    "intent first-forge\n",
    "knowledge 6\n",
    "typed max int 9223372036854775807 evidence forge-evidence\n",
    "typed min int -9223372036854775808 evidence forge-evidence\n",
    "unknown next\n",
    "record status ready evidence forge-evidence\n",
    "typed symbol symbol rust-native evidence forge-evidence\n",
    "typed type bool true evidence forge-evidence\n",
    "TINROOF-TRACE 1 fuel=13\n",
    "0 12 0 intent first-forge\n",
    "1 11 0 require record\n",
    "2 10 0 declare type bool\n",
    "3 9 1 typed type bool true evidence forge-evidence\n",
    "4 8 1 declare min int\n",
    "5 7 2 typed min int -9223372036854775808 evidence forge-evidence\n",
    "6 6 2 declare max int\n",
    "7 5 3 typed max int 9223372036854775807 evidence forge-evidence\n",
    "8 4 3 declare symbol symbol\n",
    "9 3 4 typed symbol symbol rust-native evidence forge-evidence\n",
    "10 2 5 record status ready evidence forge-evidence\n",
    "11 1 5 declare next symbol\n",
    "12 0 6 unknown next\n",
);

fn spec() -> GrantSpec {
    GrantSpec {
        id: "forge-001".into(), subject: "Ori".into(),
        not_before: 10, expires_at: 20, max_operations: 7,
        scopes: [
            Scope::Require("record".into()), Scope::Record("type".into()),
            Scope::Record("min".into()), Scope::Record("max".into()),
            Scope::Record("symbol".into()), Scope::Record("status".into()),
            Scope::Unknown("next".into()),
        ].into_iter().collect(),
        evidence_ids: ["forge-evidence".to_owned()].into_iter().collect(),
    }
}
fn grant(p: &Program) -> Grant { Grant::new(p, spec()).unwrap() }

// Compile only exact source produced by this crate from trusted test fixtures.
// No untrusted candidate executable is launched by the library.
struct Native { dir: PathBuf, exe: PathBuf }
impl Drop for Native {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.dir); }
}
impl Native {
    fn compile(p: &Program) -> Self {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let dir = loop {
            let id = SEQ.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!("tinroof-forge-{}-{id}", std::process::id()));
            match fs::create_dir(&dir) {
                Ok(()) => break dir,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => panic!("temporary directory: {e}"),
            }
        };
        let exe = dir.join(format!("candidate{}", std::env::consts::EXE_SUFFIX));
        let native = Self { dir, exe };
        let src = native.dir.join("candidate.rs");
        fs::write(&src, emit_rust(p)).unwrap();
        let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
        let result = Command::new(rustc).arg("--edition=2021").arg(&src)
            .arg("-o").arg(&native.exe).output().expect("rustc available");
        assert!(result.status.success(), "rustc failed: {}", String::from_utf8_lossy(&result.stderr));
        native
    }
    fn run(&self, fuel: u32) -> Output {
        Command::new(&self.exe).arg(fuel.to_string()).output().unwrap()
    }
}
#[test]
fn native_golden_and_authorized_parity() {
    let p = parse(SOURCE).unwrap();
    let native = Native::compile(&p);
    let result = native.run(FUEL);
    assert!(result.status.success());
    assert!(result.stderr.is_empty());
    assert_eq!(result.stdout, GOLDEN.as_bytes());
    assert_eq!(native.run(FUEL).stdout, result.stdout);
    let mut g = grant(&p);
    let verified = verify_native(&p, "Ori", 10, &mut g, FUEL, &result.stdout).unwrap();
    assert_eq!(g.state(), GrantState::Spent);
    assert_eq!(verified, execute_traced(&p, "Ori", 10, &mut grant(&p), FUEL).unwrap());
    assert_eq!(verify_native(&p, "Ori", 10, &mut g, FUEL, &result.stdout), Err(Denial::Spent));
    let high = native.run(MAX_FUEL);
    assert!(high.status.success());
    assert_eq!(verify_native(&p, "Ori", 10, &mut grant(&p), MAX_FUEL, &high.stdout).unwrap().trace.fuel_limit(), MAX_FUEL);
    for fuel in [0, FUEL - 1, MAX_FUEL + 1] {
        let denied = native.run(fuel);
        assert!(!denied.status.success());
        assert!(denied.stdout.is_empty());
    }
    for args in [vec![], vec!["bad"], vec!["13", "14"]] {
        let denied = Command::new(&native.exe).args(args).output().unwrap();
        assert!(!denied.status.success());
        assert!(denied.stdout.is_empty());
    }
}
#[test]
fn deterministic_emission_normalizes_ast() {
    let p = parse(SOURCE).unwrap();
    let equivalent = parse(&format!("# comment\r\n{}", SOURCE.replace('\n', "\r\n"))).unwrap();
    assert_eq!(emit_rust(&p), emit_rust(&equivalent));
    let a = parse("intent demo\ndeclare n int\ntyped n int +0042 evidence x").unwrap();
    let b = parse("intent demo\ndeclare n int\ntyped n int 42 evidence x").unwrap();
    assert_eq!(emit_rust(&a), emit_rust(&b));
    assert_ne!(emit_rust(&p), emit_rust(&a));
}
#[test]
fn malformed_or_tampered_candidate_does_not_spend() {
    let p = parse(SOURCE).unwrap();
    let mut g = grant(&p);
    let incorrect = [
        String::new(), GOLDEN.replace("ready", "wrong"),
        GOLDEN.replace("12 0 6", "12 0 5"), GOLDEN.replace("forge-evidence", "fake"),
        GOLDEN.replace("fuel=13", "fuel=14"), GOLDEN.replace('\n', "\r\n"),
        format!("{GOLDEN}extra\n"), GOLDEN[..GOLDEN.len()-1].into(),
        GOLDEN.replace("record status", "typed status symbol"),
    ];
    for candidate in incorrect {
        assert_eq!(verify_native(&p, "Ori", 10, &mut g, FUEL, candidate.as_bytes()), Err(Denial::NativeMismatch));
        assert_eq!(g.state(), GrantState::Active);
    }
    assert_eq!(verify_native(&p, "Ori", 10, &mut g, FUEL, &[255]), Err(Denial::NativeMismatch));
    assert!(verify_native(&p, "Ori", 10, &mut g, FUEL, GOLDEN.as_bytes()).is_ok());
}
#[test]
fn authority_and_fuel_precede_parity() {
    let p = parse(SOURCE).unwrap();
    let mut g = grant(&p);
    let other = parse("intent other").unwrap();
    assert_eq!(verify_native(&other, "Ori", 10, &mut g, FUEL, b""), Err(Denial::WrongProgram));
    assert_eq!(verify_native(&p, "other", 10, &mut g, FUEL, b""), Err(Denial::WrongSubject));
    assert_eq!(verify_native(&p, "Ori", 9, &mut g, FUEL, b""), Err(Denial::NotYetValid));
    assert_eq!(verify_native(&p, "Ori", 20, &mut g, FUEL, b""), Err(Denial::Expired));
    assert_eq!(verify_native(&p, "Ori", 10, &mut g, MAX_FUEL+1, b""), Err(Denial::InvalidFuelLimit));
    assert_eq!(verify_native(&p, "Ori", 10, &mut g, FUEL-1, b""), Err(Denial::FuelExhausted { required: FUEL, provided: FUEL-1 }));
    assert_eq!(g.state(), GrantState::Active);
    g.revoke();
    assert_eq!(verify_native(&p, "Ori", 10, &mut g, FUEL, GOLDEN.as_bytes()), Err(Denial::Revoked));
}
#[test]
fn exact_scopes_evidence_and_budget_are_required() {
    let p = parse(SOURCE).unwrap();
    let mut missing = spec(); missing.scopes.remove(&Scope::Record("status".into()));
    let mut evidence = spec(); evidence.evidence_ids.clear();
    let mut budget = spec(); budget.max_operations = 6;
    for (s, expected) in [
        (missing, Denial::MissingScope(Scope::Record("status".into()))),
        (evidence, Denial::MissingEvidence("forge-evidence".into())),
        (budget, Denial::BudgetExceeded),
    ] {
        let mut g = Grant::new(&p, s).unwrap();
        assert_eq!(verify_native(&p, "Ori", 10, &mut g, FUEL, GOLDEN.as_bytes()), Err(expected));
        assert_eq!(g.state(), GrantState::Active);
    }
}
#[test]
fn native_empty_knowledge_and_zero_operations() {
    let p = parse("intent fn").unwrap();
    let n = Native::compile(&p);
    let result = n.run(1);
    assert!(result.status.success());
    assert_eq!(result.stdout, b"TINROOF-NATIVE-CANDIDATE 1\nintent fn\nknowledge 0\nTINROOF-TRACE 1 fuel=1\n0 0 0 intent fn\n");
    let mut s = spec(); s.scopes.clear(); s.evidence_ids.clear(); s.max_operations = 0;
    assert!(verify_native(&p, "Ori", 10, &mut Grant::new(&p, s).unwrap(), 1, &result.stdout).is_ok());
}
#[test]
fn native_false_and_repeated_requirements() {
    let p = parse("intent demo\nrequire record\nrequire record\ndeclare 1-a bool\ntyped 1-a bool false evidence forge-evidence\nunknown 0").unwrap();
    let n = Native::compile(&p);
    let result = n.run(6);
    assert!(result.status.success());
    let mut s = spec();
    s.scopes = [Scope::Require("record".into()), Scope::Record("1-a".into()), Scope::Unknown("0".into())].into_iter().collect();
    s.max_operations = 4;
    let verified = verify_native(&p, "Ori", 10, &mut Grant::new(&p, s).unwrap(), 6, &result.stdout).unwrap();
    assert_eq!(verified.scoped.operations.len(), 4);
}
#[test]
fn cli_emits_exact_source_and_rejects_bad_input() {
    let result = Command::new(env!("CARGO_BIN_EXE_tinc")).args(["emit-rust", "examples/forge.tin"]).output().unwrap();
    assert!(result.status.success());
    assert_eq!(result.stdout, emit_rust(&parse(SOURCE).unwrap()).as_bytes());
    let result = Command::new(env!("CARGO_BIN_EXE_tinc")).args(["emit-rust", "examples/does-not-exist.tin"]).output().unwrap();
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
}
#[test]
fn max_instruction_count_is_native_and_bounded() {
    let mut source = String::from("intent max");
    for i in 0..MAX_FUEL-1 {
        source.push_str(&format!("\nunknown k{i}"));
    }
    let p = parse(&source).unwrap();
    let mut s = spec();
    s.scopes = (0..MAX_FUEL-1).map(|i| Scope::Unknown(format!("k{i}"))).collect();
    s.max_operations = (MAX_FUEL-1) as usize;
    let n = Native::compile(&p);
    let result = n.run(MAX_FUEL);
    assert!(result.status.success());
    let verified = verify_native(&p, "Ori", 10, &mut Grant::new(&p, s).unwrap(), MAX_FUEL, &result.stdout).unwrap();
    assert_eq!(verified.trace.fuel_used(), MAX_FUEL);
    assert_eq!(verified.scoped.receipt.knowledge.len(), (MAX_FUEL-1) as usize);
    assert!(n.run(MAX_FUEL-1).stdout.is_empty());
}
