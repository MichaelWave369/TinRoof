use tinroof::authority::{
    execute_scoped, execute_traced, Denial, Grant, GrantSpec, GrantState, Scope,
};
use tinroof::runtime::{lower, Instruction, MAX_FUEL};
use tinroof::{execute, parse, Kind, Knowledge, Program, Value};

const SOURCE: &str = include_str!("../examples/motion.tin");
const GOLDEN: &str = concat!(
    "TINROOF-TRACE 1 fuel=7\n",
    "0 6 0 intent first-motion\n",
    "1 5 0 require record\n",
    "2 4 0 declare count int\n",
    "3 3 1 typed count int -42 evidence demo-evidence\n",
    "4 2 2 record status ready evidence demo-evidence\n",
    "5 1 2 declare next symbol\n",
    "6 0 3 unknown next\n",
);

fn spec() -> GrantSpec {
    GrantSpec {
        id: "motion-001".into(),
        subject: "Ori".into(),
        not_before: 10,
        expires_at: 20,
        max_operations: 4,
        scopes: [
            Scope::Require("record".into()),
            Scope::Record("count".into()),
            Scope::Record("status".into()),
            Scope::Unknown("next".into()),
        ].into_iter().collect(),
        evidence_ids: ["demo-evidence".to_owned()].into_iter().collect(),
    }
}
fn fixture() -> (Program, Grant) {
    let program = parse(SOURCE).unwrap();
    let grant = Grant::new(&program, spec()).unwrap();
    (program, grant)
}

#[test]
fn lowering_is_complete_and_source_ordered() {
    let (p, _) = fixture();
    assert_eq!(lower(&p).instructions(), &[
        Instruction::BindIntent("first-motion".into()),
        Instruction::CheckRequirement("record".into()),
        Instruction::Declare { key: "count".into(), kind: Kind::Int },
        Instruction::WriteTyped { key: "count".into(), value: Value::Int(-42), evidence: "demo-evidence".into() },
        Instruction::WriteFact { key: "status".into(), value: "ready".into(), evidence: "demo-evidence".into() },
        Instruction::Declare { key: "next".into(), kind: Kind::Symbol },
        Instruction::WriteUnknown("next".into()),
    ]);
}

#[test]
fn inspection_requires_no_grant_and_has_version_header() {
    let (p, g) = fixture();
    let text = lower(&p).canonical_text();
    assert_eq!(text, concat!(
        "TINROOF-PLAN 1\n",
        "0 intent first-motion\n",
        "1 require record\n",
        "2 declare count int\n",
        "3 typed count int -42 evidence demo-evidence\n",
        "4 record status ready evidence demo-evidence\n",
        "5 declare next symbol\n",
        "6 unknown next\n",
    ));
    assert_eq!(g.state(), GrantState::Active);
}

#[test]
fn trace_matches_golden_bytes() {
    let (p, mut g) = fixture();
    let result = execute_traced(&p, "Ori", 10, &mut g, 7).unwrap();
    assert_eq!(result.trace.canonical_text().as_bytes(), GOLDEN.as_bytes());
    assert_eq!(result.trace.fuel_limit(), 7);
    assert_eq!(result.trace.fuel_used(), 7);
}

#[test]
fn trace_is_actual_instruction_stream() {
    let (p, mut g) = fixture();
    let result = execute_traced(&p, "Ori", 10, &mut g, 9).unwrap();
    for (pc, (event, instruction)) in result.trace.events().iter().zip(lower(&p).instructions()).enumerate() {
        assert_eq!(event.pc, pc);
        assert_eq!(&event.instruction, instruction);
        assert_eq!(event.remaining_fuel, 8 - pc as u32);
    }
    assert_eq!(result.trace.events().len(), 7);
    assert_eq!(result.trace.events().iter().map(|e| e.knowledge_count).collect::<Vec<_>>(),
        vec![0, 0, 0, 1, 2, 2, 3]);
    assert_eq!(result.scoped.receipt.knowledge.len(), 3);
}

#[test]
fn typed_and_legacy_receipts_preserved() {
    let (p, mut g) = fixture();
    let result = execute_traced(&p, "Ori", 10, &mut g, 7).unwrap();
    let k = &result.scoped.receipt.knowledge;
    assert_eq!(k["count"], Knowledge::Typed { value: Value::Int(-42), evidence: "demo-evidence".into() });
    assert_eq!(k["status"], Knowledge::Recorded { value: "ready".into(), evidence: "demo-evidence".into() });
    assert_eq!(k["next"], Knowledge::Unknown);
}

#[test]
fn old_scoped_api_matches_traced_receipt() {
    let (p, mut a) = fixture();
    let (_, mut b) = fixture();
    assert_eq!(execute_scoped(&p, "Ori", 10, &mut a).unwrap(),
        execute_traced(&p, "Ori", 10, &mut b, 7).unwrap().scoped);
    assert_eq!(a.state(), GrantState::Spent);
    assert_eq!(b.state(), GrantState::Spent);
}

#[test]
fn legacy_api_matches_scoped_knowledge() {
    let (p, mut g) = fixture();
    let old = execute(&p, "first-motion", &["record".into()].into_iter().collect(),
        &["demo-evidence".into()].into_iter().collect()).unwrap();
    assert_eq!(old, execute_traced(&p, "Ori", 10, &mut g, 7).unwrap().scoped.receipt);
}

#[test]
fn independent_fresh_grants_reproduce_identical_trace() {
    let (p, mut a) = fixture();
    let (_, mut b) = fixture();
    let a = execute_traced(&p, "Ori", 10, &mut a, 7).unwrap();
    let b = execute_traced(&p, "Ori", 10, &mut b, 7).unwrap();
    assert_eq!(a.trace.canonical_text(), b.trace.canonical_text());
    assert_eq!(a, b);
}

#[test]
fn formatting_changes_do_not_change_trace() {
    let (_, mut g) = fixture();
    let p = parse(&format!("\r\n# extra\r\n{}", SOURCE.replace("\r\n", "\n").replace('\n', "\r\n"))).unwrap();
    assert_eq!(execute_traced(&p, "Ori", 10, &mut g, 7).unwrap().trace.canonical_text(), GOLDEN);
}

#[test]
fn insufficient_fuel_is_atomic_and_retryable() {
    let (p, mut g) = fixture();
    assert_eq!(execute_traced(&p, "Ori", 10, &mut g, 6),
        Err(Denial::FuelExhausted { required: 7, provided: 6 }));
    assert_eq!(g.state(), GrantState::Active);
    assert!(execute_traced(&p, "Ori", 10, &mut g, 7).is_ok());
}

#[test]
fn zero_fuel_cannot_execute_even_an_intent() {
    let p = parse("intent first-motion").unwrap();
    let mut g = Grant::new(&p, spec()).unwrap();
    assert_eq!(execute_traced(&p, "Ori", 10, &mut g, 0),
        Err(Denial::FuelExhausted { required: 1, provided: 0 }));
    assert!(execute_traced(&p, "Ori", 10, &mut g, 1).is_ok());
}

#[test]
fn invalid_fuel_limit_refused_without_consumption() {
    let (p, mut g) = fixture();
    assert_eq!(execute_traced(&p, "Ori", 10, &mut g, MAX_FUEL + 1), Err(Denial::InvalidFuelLimit));
    assert_eq!(g.state(), GrantState::Active);
}

#[test]
fn maximum_legal_plan_executes_with_exact_fuel() {
    let p = parse(&format!("intent first-motion\n{}", "require record\n".repeat(1023))).unwrap();
    let mut s = spec();
    s.max_operations = 1023;
    let mut g = Grant::new(&p, s).unwrap();
    let result = execute_traced(&p, "Ori", 10, &mut g, MAX_FUEL).unwrap();
    assert_eq!(result.trace.fuel_used(), MAX_FUEL);
    assert_eq!(result.trace.events().last().unwrap().remaining_fuel, 0);
    assert_eq!(result.scoped.operations.len(), 1023);
}

#[test]
fn fuel_does_not_expand_scope() {
    let (p, _) = fixture();
    let mut s = spec();
    s.scopes.remove(&Scope::Record("status".into()));
    let mut g = Grant::new(&p, s).unwrap();
    assert_eq!(execute_traced(&p, "Ori", 10, &mut g, MAX_FUEL),
        Err(Denial::MissingScope(Scope::Record("status".into()))));
    assert_eq!(g.state(), GrantState::Active);
}

#[test]
fn fuel_does_not_expand_operation_budget() {
    let (p, _) = fixture();
    let mut s = spec();
    s.max_operations = 3;
    let mut g = Grant::new(&p, s).unwrap();
    assert_eq!(execute_traced(&p, "Ori", 10, &mut g, MAX_FUEL), Err(Denial::BudgetExceeded));
}

#[test]
fn evidence_denial_precedes_execution() {
    let (p, _) = fixture();
    let mut s = spec();
    s.evidence_ids.clear();
    let mut g = Grant::new(&p, s).unwrap();
    assert_eq!(execute_traced(&p, "Ori", 10, &mut g, 7),
        Err(Denial::MissingEvidence("demo-evidence".into())));
}

#[test]
fn altered_instruction_order_is_not_authorized() {
    let (_, mut g) = fixture();
    let p = parse(&SOURCE.replace("\r\n", "\n").replace("record status ready evidence demo-evidence\ndeclare next symbol",
        "declare next symbol\nrecord status ready evidence demo-evidence")).unwrap();
    assert_eq!(execute_traced(&p, "Ori", 10, &mut g, 7), Err(Denial::WrongProgram));
}

#[test]
fn subject_authority_is_checked_before_fuel() {
    let (p, mut g) = fixture();
    assert_eq!(execute_traced(&p, "Relay", 10, &mut g, 0), Err(Denial::WrongSubject));
}

#[test]
fn revocation_and_expiration_still_block_trace_execution() {
    let (p, mut g) = fixture();
    assert_eq!(execute_traced(&p, "Ori", 20, &mut g, 7), Err(Denial::Expired));
    g.revoke();
    assert_eq!(execute_traced(&p, "Ori", 10, &mut g, 7), Err(Denial::Revoked));
}

#[test]
fn spent_grant_cannot_switch_execution_api() {
    let (p, mut g) = fixture();
    execute_traced(&p, "Ori", 10, &mut g, 7).unwrap();
    assert_eq!(execute_scoped(&p, "Ori", 10, &mut g), Err(Denial::Spent));
    assert_eq!(execute_traced(&p, "Ori", 10, &mut g, 7), Err(Denial::Spent));
    let (_, mut h) = fixture();
    execute_scoped(&p, "Ori", 10, &mut h).unwrap();
    assert_eq!(execute_traced(&p, "Ori", 10, &mut h, 7), Err(Denial::Spent));
}

#[test]
fn canonical_literals_cover_all_types() {
    let p = parse("intent first-motion\ndeclare a bool\ntyped a bool false evidence demo-evidence\ndeclare b symbol\ntyped b symbol Alpha-9 evidence demo-evidence\ndeclare c int\ntyped c int +0009 evidence demo-evidence").unwrap();
    let mut s = spec();
    s.scopes = ["a", "b", "c"].into_iter().map(|key| Scope::Record(key.into())).collect();
    let mut g = Grant::new(&p, s).unwrap();
    let trace = execute_traced(&p, "Ori", 10, &mut g, 7).unwrap().trace.canonical_text();
    assert!(trace.contains("typed a bool false evidence demo-evidence\n"));
    assert!(trace.contains("typed b symbol Alpha-9 evidence demo-evidence\n"));
    assert!(trace.contains("typed c int 9 evidence demo-evidence\n"));
}

#[test]
fn fuel_is_explicit_in_trace_and_changes_bytes() {
    let (p, mut a) = fixture();
    let (_, mut b) = fixture();
    let a = execute_traced(&p, "Ori", 10, &mut a, 7).unwrap();
    let b = execute_traced(&p, "Ori", 10, &mut b, 8).unwrap();
    assert_eq!(a.scoped, b.scoped);
    assert_ne!(a.trace.canonical_text(), b.trace.canonical_text());
}

#[test]
fn cli_plan_is_inspection_only_and_matches_library() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/motion.tin");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_tinc"))
        .arg("plan").arg(source).output().unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, lower(&parse(SOURCE).unwrap()).canonical_text().into_bytes());
    assert!(output.stderr.is_empty());
}

#[test]
fn cli_does_not_offer_untrusted_execution() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_tinc"))
        .args(["run", "examples/motion.tin"]).output().unwrap();
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
}
