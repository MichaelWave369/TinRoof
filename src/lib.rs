#![forbid(unsafe_code)]
use std::collections::{BTreeMap, BTreeSet};

pub mod authority;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Statement {
    Intent(String),
    Require(String),
    Record { key: String, value: String, evidence: String },
    Unknown(String),
    Declare { key: String, kind: Kind },
    Typed { key: String, value: Value, evidence: String },
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program(Vec<Statement>);
fn identifier(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
pub fn parse(source: &str) -> Result<Program, String> {
    if source.len() > 65536 { return Err("source limit".into()); }
    let mut statements = Vec::new();
    for (i, line) in source.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        let t: Vec<_> = line.split_ascii_whitespace().collect();
        let stmt = match t.as_slice() {
            ["intent", id] if identifier(id) => Statement::Intent((*id).into()),
            ["require", cap] if identifier(cap) => Statement::Require((*cap).into()),
            ["record", key, value, "evidence", evidence] if [key, value, evidence].iter().all(|s| identifier(s)) =>
                Statement::Record { key: (*key).into(), value: (*value).into(), evidence: (*evidence).into() },
            ["declare", key, kind] if identifier(key) => Statement::Declare { key: (*key).into(), kind: Kind::parse(kind)? },
            ["typed", key, kind, value, "evidence", evidence] if identifier(key) && identifier(evidence) => Statement::Typed { key: (*key).into(), value: Value::parse(Kind::parse(kind)?, value)?, evidence: (*evidence).into() },
            ["unknown", key] if identifier(key) => Statement::Unknown((*key).into()),
            _ => return Err(format!("invalid statement at line {}", i + 1)),
        };
        statements.push(stmt);
        if statements.len() > 1024 { return Err("statement limit".into()); }
    }
    if !matches!(statements.first(), Some(Statement::Intent(_))) ||
        statements.iter().filter(|s| matches!(s, Statement::Intent(_))).count() != 1 {
        return Err("exactly one leading intent required".into());
    }
    validate(&statements)?;
    Ok(Program(statements))
}
#[derive(Debug, PartialEq, Eq)]
pub enum Knowledge { Unknown, Typed { value: Value, evidence: String }, Recorded { value: String, evidence: String } }
#[derive(Debug, PartialEq, Eq)]
pub struct Receipt { pub intent: String, pub knowledge: BTreeMap<String, Knowledge> }

/// Host supplies trusted grants and an evidence allowlist. Source cannot grant itself authority.
/// Evidence membership is not proof of truth.
/// This is the legacy coarse-grained interpreter; hosted collaboration should
/// use authority::execute_scoped and never fall back here after a denial.
pub fn execute(program: &Program, approved_intent: &str, grants: &BTreeSet<String>, evidence_ids: &BTreeSet<String>) -> Result<Receipt, String> {
    let mut knowledge = BTreeMap::new();
    for stmt in &program.0 {
        match stmt {
            Statement::Intent(id) if id != approved_intent => return Err("intent mismatch".into()),
            Statement::Intent(_) => {},
            Statement::Require(cap) if !grants.contains(cap) => return Err(format!("denied: {cap}")),
            Statement::Require(_) => {},
            Statement::Record { key, value, evidence } => {
                if !grants.contains("record") { return Err("denied: record".into()); }
                if !evidence_ids.contains(evidence) { return Err("unknown evidence".into()); }
                if knowledge.insert(key.clone(), Knowledge::Recorded { value: value.clone(), evidence: evidence.clone() }).is_some() { return Err("duplicate knowledge key".into()); }
            },
            Statement::Declare { .. } => {},
            Statement::Typed { key, value, evidence } => {
                if !grants.contains("record") { return Err("denied: record".into()); }
                if !evidence_ids.contains(evidence) { return Err("unknown evidence".into()); }
                if knowledge.insert(key.clone(), Knowledge::Typed { value: value.clone(), evidence: evidence.clone() }).is_some() { return Err("duplicate knowledge key".into()); }
            },
            Statement::Unknown(key) => {
                if !grants.contains("record") { return Err("denied: record".into()); }
                if knowledge.insert(key.clone(), Knowledge::Unknown).is_some() { return Err("duplicate knowledge key".into()); }
            }
        }
    }
    Ok(Receipt { intent: approved_intent.into(), knowledge })
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind { Bool, Int, Symbol }
impl Kind {
    fn parse(s: &str) -> Result<Self, String> {
        match s { "bool" => Ok(Self::Bool), "int" => Ok(Self::Int), "symbol" => Ok(Self::Symbol), _ => Err("unknown type".into()) }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value { Bool(bool), Int(i64), Symbol(String) }
impl Value {
    fn parse(kind: Kind, s: &str) -> Result<Self, String> {
        match kind {
            Kind::Bool => match s { "true" => Ok(Self::Bool(true)), "false" => Ok(Self::Bool(false)), _ => Err("invalid bool".into()) },
            Kind::Int => s.parse::<i64>().map(Self::Int).map_err(|_| "invalid int".into()),
            Kind::Symbol if identifier(s) => Ok(Self::Symbol(s.into())),
            Kind::Symbol => Err("invalid symbol".into()),
        }
    }
    fn kind(&self) -> Kind { match self { Self::Bool(_) => Kind::Bool, Self::Int(_) => Kind::Int, Self::Symbol(_) => Kind::Symbol } }
}
fn validate(statements: &[Statement]) -> Result<(), String> {
    let mut declared = BTreeMap::new();
    let mut assigned = BTreeSet::new();
    for stmt in statements {
        match stmt {
            Statement::Declare { key, kind } => {
                if assigned.contains(key) || declared.insert(key.clone(), *kind).is_some() { return Err("late or duplicate declaration".into()); }
            },
            Statement::Typed { key, value, .. } => {
                if declared.get(key) != Some(&value.kind()) { return Err("undeclared or mismatched type".into()); }
                if !assigned.insert(key.clone()) { return Err("duplicate knowledge key".into()); }
            },
            Statement::Record { key, .. } => {
                if declared.contains_key(key) { return Err("typed key requires typed assignment".into()); }
                if !assigned.insert(key.clone()) { return Err("duplicate knowledge key".into()); }
            },
            Statement::Unknown(key) => {
                if !assigned.insert(key.clone()) { return Err("duplicate knowledge key".into()); }
            },
            _ => {},
        }
    }
    if declared.keys().any(|key| !assigned.contains(key)) { return Err("unresolved declaration: use unknown explicitly".into()); }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn set(s: &str) -> BTreeSet<String> { [s.to_owned()].into_iter().collect() }
    fn run(s: &str) -> Result<Receipt, String> { execute(&parse(s)?, "demo", &set("record"), &set("e1")) }
    #[test] fn replay() { let s = "intent demo\nrecord a yes evidence e1\nunknown b"; assert_eq!(run(s), run(s)); assert!(run(s).is_ok()); }
    #[test] fn no_self_grant() { assert!(run("intent demo\nrequire network").is_err()); }
    #[test] fn wrong_intent() { assert!(run("intent other").is_err()); }
    #[test] fn missing_evidence() { assert!(run("intent demo\nrecord a yes evidence e2").is_err()); }
    #[test] fn duplicate() { assert!(run("intent demo\nunknown a\nunknown a").is_err()); }
    #[test] fn bad_syntax() { assert!(parse("intent demo\nlaunch shell").is_err()); }
    #[test] fn multiple_intents() { assert!(parse("intent demo\nintent other").is_err()); }
    #[test] fn default_deny() { assert!(execute(&parse("intent demo\nunknown a").unwrap(), "demo", &BTreeSet::new(), &BTreeSet::new()).is_err()); }
    #[test] fn typed_ok() { let r = run("intent demo\ndeclare a int\ntyped a int -42 evidence e1").unwrap(); assert_eq!(r.knowledge["a"], Knowledge::Typed { value: Value::Int(-42), evidence: "e1".into() }); }
    #[test] fn type_mismatch() { assert!(parse("intent demo\ndeclare a bool\ntyped a int 1 evidence e1").is_err()); }
    #[test] fn overflow() { assert!(parse("intent demo\ndeclare a int\ntyped a int 9223372036854775808 evidence e1").is_err()); }
    #[test] fn undeclared() { assert!(parse("intent demo\ntyped a bool true evidence e1").is_err()); }
    #[test] fn explicit_unknown() { assert!(run("intent demo\ndeclare a bool\nunknown a").is_ok()); }
    #[test] fn missing_assignment() { assert!(parse("intent demo\ndeclare a bool").is_err()); }
    #[test] fn legacy_bypass() { assert!(parse("intent demo\ndeclare a bool\nrecord a true evidence e1").is_err()); }
    #[test] fn typed_evidence_denial() { assert!(run("intent demo\ndeclare a bool\ntyped a bool true evidence e2").is_err()); }
    #[test] fn typed_authority_denial() { assert!(execute(&parse("intent demo\ndeclare a bool\ntyped a bool true evidence e1").unwrap(), "demo", &BTreeSet::new(), &set("e1")).is_err()); }
    #[test] fn source_limit() { assert!(parse(&"x".repeat(65537)).is_err()); }
}
