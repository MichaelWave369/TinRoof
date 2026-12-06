//! First Boundary: host-issued, exact-program, single-use authority.
//!
//! This is an in-process policy model, not an authentication or sandbox system.
//! The embedding host owns subject authentication, grant issuance, trusted time,
//! and grant persistence. Source text cannot issue or broaden a grant.

use super::{identifier, Program, Receipt, Statement};
use super::runtime::{self, EngineError, Trace};
use std::collections::BTreeSet;

/// Each scope is exact, case-sensitive, and has no wildcard semantics.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Scope {
    /// Permit an explicit requirement check, not an external operation.
    Require(String),
    /// Record a value (typed or legacy) under exactly this key.
    Record(String),
    /// Record explicit uncertainty under exactly this key.
    Unknown(String),
}

impl Scope {
    fn resource(&self) -> &str {
        match self {
            Self::Require(s) | Self::Record(s) | Self::Unknown(s) => s,
        }
    }
}

/// Trusted host configuration. Time is an integer tick supplied by the host.
/// The validity interval is [not_before, expires_at).
#[derive(Debug)]
pub struct GrantSpec {
    pub id: String,
    pub subject: String,
    pub not_before: u64,
    pub expires_at: u64,
    pub max_operations: usize,
    pub scopes: BTreeSet<Scope>,
    pub evidence_ids: BTreeSet<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrantState {
    Active,
    Spent,
    Revoked,
}

/// Deliberately non-Clone: a particular grant object can be consumed once.
/// Host persistence and global uniqueness of IDs are outside this prototype.
pub struct Grant {
    spec: GrantSpec,
    approved_program: Program,
    state: GrantState,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Denial {
    InvalidGrant,
    Spent,
    Revoked,
    WrongSubject,
    WrongProgram,
    NotYetValid,
    Expired,
    BudgetExceeded,
    MissingScope(Scope),
    MissingEvidence(String),
    Interpreter(String),
    InvalidFuelLimit,
    NativeMismatch,
    FuelExhausted { required: u32, provided: u32 },
}

impl Grant {
    /// Issuance is a trusted host action; it does not infer scopes from source.
    /// Program binding compares the validated AST, not the original file bytes.
    pub fn new(approved_program: &Program, spec: GrantSpec) -> Result<Self, Denial> {
        if !identifier(&spec.id)
            || !identifier(&spec.subject)
            || spec.not_before >= spec.expires_at
            || spec.max_operations > 1024
            || spec.scopes.len() > 1024
            || spec.evidence_ids.len() > 1024
            || spec.scopes.iter().any(|scope| !identifier(scope.resource()))
            || spec.evidence_ids.iter().any(|id| !identifier(id))
        {
            return Err(Denial::InvalidGrant);
        }
        Ok(Self {
            spec,
            approved_program: approved_program.clone(),
            state: GrantState::Active,
        })
    }

    pub fn state(&self) -> GrantState {
        self.state
    }

    /// Revocation is terminal. A spent grant stays spent.
    pub fn revoke(&mut self) {
        if self.state == GrantState::Active {
            self.state = GrantState::Revoked;
        }
    }

    /// Check this exact request without running it or consuming authority.
    /// Returned scopes preserve source order, including repeated requirements.
    pub fn preview(
        &self,
        program: &Program,
        authenticated_subject: &str,
        now: u64,
    ) -> Result<Vec<Scope>, Denial> {
        match self.state {
            GrantState::Spent => return Err(Denial::Spent),
            GrantState::Revoked => return Err(Denial::Revoked),
            GrantState::Active => {}
        }
        if self.spec.subject != authenticated_subject {
            return Err(Denial::WrongSubject);
        }
        if &self.approved_program != program {
            return Err(Denial::WrongProgram);
        }
        if now < self.spec.not_before {
            return Err(Denial::NotYetValid);
        }
        if now >= self.spec.expires_at {
            return Err(Denial::Expired);
        }

        let mut operations = Vec::new();
        for stmt in &program.0 {
            let (scope, evidence) = match stmt {
                Statement::Intent(_) | Statement::Declare { .. } => continue,
                Statement::Require(cap) => (Scope::Require(cap.clone()), None),
                Statement::Record { key, evidence, .. }
                | Statement::Typed { key, evidence, .. } => {
                    (Scope::Record(key.clone()), Some(evidence))
                }
                Statement::Unknown(key) => (Scope::Unknown(key.clone()), None),
            };
            if operations.len() >= self.spec.max_operations {
                return Err(Denial::BudgetExceeded);
            }
            if !self.spec.scopes.contains(&scope) {
                return Err(Denial::MissingScope(scope));
            }
            if let Some(id) = evidence {
                if !self.spec.evidence_ids.contains(id) {
                    return Err(Denial::MissingEvidence(id.clone()));
                }
            }
            operations.push(scope);
        }
        Ok(operations)
    }
}

/// A successful execution receipt is an unsigned, in-memory record, not proof
/// of the subject's identity or the truth of referenced evidence.
#[derive(Debug, PartialEq, Eq)]
pub struct ScopedReceipt {
    pub grant_id: String,
    pub subject: String,
    pub executed_at: u64,
    pub operations: Vec<Scope>,
    pub receipt: Receipt,
}

/// Recheck everything at execution; consume this grant only on success.
/// The underlying interpreter has no external effects, so a denial cannot
/// expose partial results or externally mutate state.
pub fn execute_scoped(
    program: &Program,
    authenticated_subject: &str,
    now: u64,
    grant: &mut Grant,
) -> Result<ScopedReceipt, Denial> {
    execute_traced(program, authenticated_subject, now, grant, runtime::MAX_FUEL)
        .map(|execution| execution.scoped)
}

/// Successful scoped execution and its actual instruction trace.
#[derive(Debug, PartialEq, Eq)]
pub struct TracedReceipt {
    pub scoped: ScopedReceipt,
    pub trace: Trace,
}

/// Exact grant preflight precedes fuel admission and all instruction execution.
/// Failed execution returns neither a receipt nor a partial trace and does not
/// consume the grant. The trace is not itself a grant or an authentication proof.
pub fn execute_traced(
    program: &Program,
    authenticated_subject: &str,
    now: u64,
    grant: &mut Grant,
    fuel_limit: u32,
) -> Result<TracedReceipt, Denial> {
    execute_checked(program, authenticated_subject, now, grant, fuel_limit, None)
}

/// Admit a native candidate only if its complete canonical bytes match a fresh
/// authorized interpreter execution. The candidate is never itself authority.
/// On mismatch no receipt is returned and the grant remains active.
pub fn verify_native(
    program: &Program,
    authenticated_subject: &str,
    now: u64,
    grant: &mut Grant,
    fuel_limit: u32,
    candidate: &[u8],
) -> Result<TracedReceipt, Denial> {
    execute_checked(program, authenticated_subject, now, grant, fuel_limit, Some(candidate))
}

fn execute_checked(
    program: &Program,
    authenticated_subject: &str,
    now: u64,
    grant: &mut Grant,
    fuel_limit: u32,
    candidate: Option<&[u8]>,
) -> Result<TracedReceipt, Denial> {
    let operations = grant.preview(program, authenticated_subject, now)?;
    // Internal coarse capabilities are derived only after all exact checks.
    let mut internal_grants = BTreeSet::new();
    for scope in &operations {
        match scope {
            Scope::Require(cap) => {
                internal_grants.insert(cap.clone());
            }
            Scope::Record(_) | Scope::Unknown(_) => {
                internal_grants.insert("record".to_owned());
            }
        }
    }
    let intent = match program.0.first() {
        Some(Statement::Intent(id)) => id,
        _ => return Err(Denial::InvalidGrant),
    };
    let execution = runtime::run(program, intent, &internal_grants, &grant.spec.evidence_ids, fuel_limit)
        .map_err(|error| match error {
            EngineError::InvalidFuelLimit => Denial::InvalidFuelLimit,
            EngineError::FuelExhausted { required, provided } => Denial::FuelExhausted { required, provided },
            EngineError::Policy(message) => Denial::Interpreter(message),
        })?;
    if let Some(candidate) = candidate {
        let expected = crate::forge::candidate_text(&execution.receipt, &execution.trace);
        if candidate != expected.as_bytes() {
            return Err(Denial::NativeMismatch);
        }
    }
    grant.state = GrantState::Spent;
    Ok(TracedReceipt {
        scoped: ScopedReceipt {
            grant_id: grant.spec.id.clone(),
            subject: grant.spec.subject.clone(),
            executed_at: now,
            operations,
            receipt: execution.receipt,
        },
        trace: execution.trace,
    })
}
