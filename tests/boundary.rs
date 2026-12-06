use tinroof::authority::{execute_scoped, Denial, Grant, GrantSpec, GrantState, Scope};
use tinroof::{parse, Knowledge, Program, Value};

const SOURCE: &str = "intent demo\nrequire record\ndeclare ready bool\ntyped ready bool true evidence e1\nunknown next";

fn spec() -> GrantSpec {
    GrantSpec {
        id: "grant-001".into(),
        subject: "Ori".into(),
        not_before: 10,
        expires_at: 20,
        max_operations: 3,
        scopes: [
            Scope::Require("record".into()),
            Scope::Record("ready".into()),
            Scope::Unknown("next".into()),
        ]
        .into_iter()
        .collect(),
        evidence_ids: ["e1".to_owned()].into_iter().collect(),
    }
}

fn program_and_grant() -> (Program, Grant) {
    let p = parse(SOURCE).unwrap();
    let g = Grant::new(&p, spec()).unwrap();
    (p, g)
}

#[test]
fn approved_execution_returns_bounded_receipt() {
    let (p, mut g) = program_and_grant();
    let receipt = execute_scoped(&p, "Ori", 10, &mut g).unwrap();
    assert_eq!(receipt.grant_id, "grant-001");
    assert_eq!(receipt.subject, "Ori");
    assert_eq!(receipt.executed_at, 10);
    assert_eq!(receipt.receipt.intent, "demo");
    assert_eq!(receipt.operations, vec![
        Scope::Require("record".into()), Scope::Record("ready".into()),
        Scope::Unknown("next".into())
    ]);
    assert_eq!(receipt.receipt.knowledge["ready"], Knowledge::Typed {
        value: Value::Bool(true), evidence: "e1".into()
    });
    assert_eq!(receipt.receipt.knowledge["next"], Knowledge::Unknown);
    assert_eq!(g.state(), GrantState::Spent);
}

#[test]
fn subject_substitution_denied() {
    let (p, mut g) = program_and_grant();
    assert_eq!(execute_scoped(&p, "Relay", 10, &mut g), Err(Denial::WrongSubject));
    assert_eq!(g.state(), GrantState::Active);
}

#[test]
fn program_value_substitution_denied() {
    let (_, mut g) = program_and_grant();
    let p = parse(&SOURCE.replace("true", "false")).unwrap();
    assert_eq!(execute_scoped(&p, "Ori", 10, &mut g), Err(Denial::WrongProgram));
}

#[test]
fn intent_substitution_denied() {
    let (_, mut g) = program_and_grant();
    let p = parse(&SOURCE.replace("intent demo", "intent other")).unwrap();
    assert_eq!(execute_scoped(&p, "Ori", 10, &mut g), Err(Denial::WrongProgram));
}

#[test]
fn evidence_substitution_denied() {
    let (_, mut g) = program_and_grant();
    let p = parse(&SOURCE.replace("evidence e1", "evidence e2")).unwrap();
    assert_eq!(execute_scoped(&p, "Ori", 10, &mut g), Err(Denial::WrongProgram));
}

#[test]
fn formatting_only_changes_preserve_ast_binding() {
    let (_, mut g) = program_and_grant();
    let p = parse(&format!("# comment\n\n{SOURCE}\n")).unwrap();
    assert!(execute_scoped(&p, "Ori", 10, &mut g).is_ok());
}

#[test]
fn validity_window_is_half_open() {
    let (p, mut g) = program_and_grant();
    assert_eq!(execute_scoped(&p, "Ori", 9, &mut g), Err(Denial::NotYetValid));
    assert_eq!(execute_scoped(&p, "Ori", 20, &mut g), Err(Denial::Expired));
    assert_eq!(g.state(), GrantState::Active);
    assert!(execute_scoped(&p, "Ori", 19, &mut g).is_ok());
}

#[test]
fn preview_does_not_consume_and_execution_rechecks() {
    let (p, mut g) = program_and_grant();
    assert_eq!(g.preview(&p, "Ori", 10).unwrap().len(), 3);
    assert_eq!(g.preview(&p, "Ori", 10).unwrap().len(), 3);
    assert_eq!(g.state(), GrantState::Active);
    assert_eq!(execute_scoped(&p, "Ori", 20, &mut g), Err(Denial::Expired));
}

#[test]
fn successful_grant_cannot_be_replayed() {
    let (p, mut g) = program_and_grant();
    execute_scoped(&p, "Ori", 10, &mut g).unwrap();
    assert_eq!(execute_scoped(&p, "Ori", 11, &mut g), Err(Denial::Spent));
    assert_eq!(g.preview(&p, "Ori", 11), Err(Denial::Spent));
    g.revoke();
    assert_eq!(g.state(), GrantState::Spent);
}

#[test]
fn revocation_after_preview_blocks_execution() {
    let (p, mut g) = program_and_grant();
    g.preview(&p, "Ori", 10).unwrap();
    g.revoke();
    g.revoke();
    assert_eq!(execute_scoped(&p, "Ori", 10, &mut g), Err(Denial::Revoked));
}

#[test]
fn require_record_does_not_grant_writes() {
    let p = parse(SOURCE).unwrap();
    let mut s = spec();
    s.scopes.remove(&Scope::Record("ready".into()));
    let mut g = Grant::new(&p, s).unwrap();
    assert_eq!(execute_scoped(&p, "Ori", 10, &mut g),
        Err(Denial::MissingScope(Scope::Record("ready".into()))));
    assert_eq!(g.state(), GrantState::Active);
}

#[test]
fn write_grant_does_not_satisfy_requirement() {
    let p = parse(SOURCE).unwrap();
    let mut s = spec();
    s.scopes.remove(&Scope::Require("record".into()));
    let mut g = Grant::new(&p, s).unwrap();
    assert_eq!(execute_scoped(&p, "Ori", 10, &mut g),
        Err(Denial::MissingScope(Scope::Require("record".into()))));
}

#[test]
fn known_and_unknown_permissions_are_distinct() {
    let p = parse(SOURCE).unwrap();
    let mut s = spec();
    s.scopes.remove(&Scope::Unknown("next".into()));
    s.scopes.insert(Scope::Record("next".into()));
    let mut g = Grant::new(&p, s).unwrap();
    assert_eq!(execute_scoped(&p, "Ori", 10, &mut g),
        Err(Denial::MissingScope(Scope::Unknown("next".into()))));
}

#[test]
fn resource_case_is_exact() {
    let p = parse(SOURCE).unwrap();
    let mut s = spec();
    s.scopes.remove(&Scope::Record("ready".into()));
    s.scopes.insert(Scope::Record("Ready".into()));
    let mut g = Grant::new(&p, s).unwrap();
    assert_eq!(execute_scoped(&p, "Ori", 10, &mut g),
        Err(Denial::MissingScope(Scope::Record("ready".into()))));
}

#[test]
fn wildcard_scope_is_invalid() {
    let p = parse(SOURCE).unwrap();
    let mut s = spec();
    s.scopes.insert(Scope::Record("*".into()));
    assert!(matches!(Grant::new(&p, s), Err(Denial::InvalidGrant)));
}

#[test]
fn scoped_evidence_allowlist_is_mandatory() {
    let p = parse(SOURCE).unwrap();
    let mut s = spec();
    s.evidence_ids.clear();
    let mut g = Grant::new(&p, s).unwrap();
    assert_eq!(execute_scoped(&p, "Ori", 10, &mut g), Err(Denial::MissingEvidence("e1".into())));
    assert_eq!(g.state(), GrantState::Active);
}

#[test]
fn insufficient_budget_fails_atomically() {
    let p = parse(SOURCE).unwrap();
    let mut s = spec();
    s.max_operations = 2;
    let mut g = Grant::new(&p, s).unwrap();
    assert_eq!(execute_scoped(&p, "Ori", 10, &mut g), Err(Denial::BudgetExceeded));
    assert_eq!(g.state(), GrantState::Active);
}

#[test]
fn repeated_requirements_count_against_budget() {
    let p = parse("intent demo\nrequire record\nrequire record").unwrap();
    let mut s = spec();
    s.max_operations = 1;
    let mut g = Grant::new(&p, s).unwrap();
    assert_eq!(execute_scoped(&p, "Ori", 10, &mut g), Err(Denial::BudgetExceeded));
}

#[test]
fn zero_budget_allows_intent_only() {
    let p = parse("intent demo").unwrap();
    let mut s = spec();
    s.max_operations = 0;
    s.scopes.clear();
    s.evidence_ids.clear();
    let mut g = Grant::new(&p, s).unwrap();
    let r = execute_scoped(&p, "Ori", 10, &mut g).unwrap();
    assert!(r.operations.is_empty());
    assert!(r.receipt.knowledge.is_empty());
}

#[test]
fn unusable_grant_configuration_is_rejected() {
    let p = parse(SOURCE).unwrap();
    let mut s = spec();
    s.expires_at = s.not_before;
    assert!(matches!(Grant::new(&p, s), Err(Denial::InvalidGrant)));
    let mut s = spec();
    s.subject.clear();
    assert!(matches!(Grant::new(&p, s), Err(Denial::InvalidGrant)));
    let mut s = spec();
    s.max_operations = 1025;
    assert!(matches!(Grant::new(&p, s), Err(Denial::InvalidGrant)));
}

#[test]
fn legacy_record_must_also_have_exact_scope() {
    let p = parse("intent demo\nrecord ready yes evidence e1").unwrap();
    let mut s = spec();
    s.scopes.remove(&Scope::Record("ready".into()));
    let mut g = Grant::new(&p, s).unwrap();
    assert_eq!(execute_scoped(&p, "Ori", 10, &mut g),
        Err(Denial::MissingScope(Scope::Record("ready".into()))));
}

#[test]
fn failed_request_does_not_consume_valid_grant() {
    let (p, mut g) = program_and_grant();
    assert_eq!(execute_scoped(&p, "Relay", 10, &mut g), Err(Denial::WrongSubject));
    assert!(execute_scoped(&p, "Ori", 10, &mut g).is_ok());
}

#[test]
fn identical_fresh_host_grants_produce_equal_receipts() {
    let (p1, mut g1) = program_and_grant();
    let (p2, mut g2) = program_and_grant();
    assert_eq!(execute_scoped(&p1, "Ori", 10, &mut g1),
        execute_scoped(&p2, "Ori", 10, &mut g2));
}
