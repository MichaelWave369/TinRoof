use tinroof::authority::{execute_traced, Denial, Grant, GrantSpec, Scope};
use tinroof::{parse, Program};

fn issue(program: &Program) -> Grant {
    // Synthetic host fixture; never infer production authority from source.
    Grant::new(program, GrantSpec {
        id: "motion-001".into(), subject: "Ori".into(),
        not_before: 10, expires_at: 20, max_operations: 4,
        scopes: [
            Scope::Require("record".into()),
            Scope::Record("count".into()),
            Scope::Record("status".into()),
            Scope::Unknown("next".into()),
        ].into_iter().collect(),
        evidence_ids: ["demo-evidence".to_owned()].into_iter().collect(),
    }).expect("valid grant")
}

fn main() {
    let program = parse(include_str!("motion.tin")).expect("valid program");
    let mut grant = issue(&program);
    assert_eq!(execute_traced(&program, "Ori", 10, &mut grant, 6),
        Err(Denial::FuelExhausted { required: 7, provided: 6 }));
    let first = execute_traced(&program, "Ori", 10, &mut grant, 7).expect("authorized");
    print!("{}", first.trace.canonical_text());
    assert_eq!(execute_traced(&program, "Ori", 10, &mut grant, 7), Err(Denial::Spent));
    // Independent synthetic grant object, not reuse of a spent object.
    let second = execute_traced(&program, "Ori", 10, &mut issue(&program), 7).expect("authorized");
    assert_eq!(first, second);
    assert_eq!(first.trace.canonical_text(), second.trace.canonical_text());
    println!("First Motion: identical trace; spent grant refused");
}
