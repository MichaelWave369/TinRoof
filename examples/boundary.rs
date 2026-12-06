use tinroof::authority::{execute_scoped, Grant, GrantSpec, Scope};
use tinroof::parse;

fn main() {
    let program = parse(include_str!("boundary.tin")).expect("valid example");
    // Illustrative trusted host: these literals are deliberately synthetic.
    let mut grant = Grant::new(
        &program,
        GrantSpec {
            id: "example-001".into(),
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
            evidence_ids: ["demo-evidence".to_owned()].into_iter().collect(),
        },
    )
    .expect("valid grant");
    println!("Preview: {:?}", grant.preview(&program, "Ori", 10));
    let result = execute_scoped(&program, "Ori", 10, &mut grant).expect("authorized execution");
    println!("Receipt: {result:#?}");
    println!("Replay: {:?}", execute_scoped(&program, "Ori", 11, &mut grant));
}
