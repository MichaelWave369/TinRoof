//! First Motion: deterministic lowering, bounded instruction execution and trace.
//! Only the checked interpreter may execute a plan. Public lowering is inspection,
//! not authorization, and a trace is a reproducible record, not a signature.

use super::{Kind, Knowledge, Program, Receipt, Statement, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

pub const MAX_FUEL: u32 = 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Instruction {
    BindIntent(String),
    CheckRequirement(String),
    Declare { key: String, kind: Kind },
    WriteFact { key: String, value: String, evidence: String },
    WriteTyped { key: String, value: Value, evidence: String },
    WriteUnknown(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan(Vec<Instruction>);

impl Plan {
    pub fn instructions(&self) -> &[Instruction] {
        &self.0
    }

    /// Stable, versioned, LF-delimited inspection format, not an execution receipt.
    pub fn canonical_text(&self) -> String {
        let mut result = String::from("TINROOF-PLAN 1\n");
        for (pc, instruction) in self.0.iter().enumerate() {
            writeln!(result, "{pc} {}", instruction.text()).expect("String write");
        }
        result
    }
}

pub fn lower(program: &Program) -> Plan {
    Plan(program.0.iter().map(|stmt| match stmt {
        Statement::Intent(intent) => Instruction::BindIntent(intent.clone()),
        Statement::Require(cap) => Instruction::CheckRequirement(cap.clone()),
        Statement::Declare { key, kind } => Instruction::Declare { key: key.clone(), kind: *kind },
        Statement::Record { key, value, evidence } => Instruction::WriteFact {
            key: key.clone(), value: value.clone(), evidence: evidence.clone(),
        },
        Statement::Typed { key, value, evidence } => Instruction::WriteTyped {
            key: key.clone(), value: value.clone(), evidence: evidence.clone(),
        },
        Statement::Unknown(key) => Instruction::WriteUnknown(key.clone()),
    }).collect())
}

fn kind_text(kind: Kind) -> &'static str {
    match kind {
        Kind::Bool => "bool",
        Kind::Int => "int",
        Kind::Symbol => "symbol",
    }
}

impl Instruction {
    pub(crate) fn text(&self) -> String {
        match self {
            Self::BindIntent(id) => format!("intent {id}"),
            Self::CheckRequirement(cap) => format!("require {cap}"),
            Self::Declare { key, kind } => format!("declare {key} {}", kind_text(*kind)),
            Self::WriteFact { key, value, evidence } => format!("record {key} {value} evidence {evidence}"),
            Self::WriteTyped { key, value, evidence } => {
                let literal = match value {
                    Value::Bool(value) => value.to_string(),
                    Value::Int(value) => value.to_string(),
                    Value::Symbol(value) => value.clone(),
                };
                format!("typed {key} {} {literal} evidence {evidence}", kind_text(value.kind()))
            }
            Self::WriteUnknown(key) => format!("unknown {key}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceEvent {
    pub pc: usize,
    pub instruction: Instruction,
    pub remaining_fuel: u32,
    pub knowledge_count: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Trace {
    fuel_limit: u32,
    events: Vec<TraceEvent>,
}

impl Trace {
    pub fn events(&self) -> &[TraceEvent] {
        &self.events
    }

    pub fn fuel_limit(&self) -> u32 {
        self.fuel_limit
    }

    pub fn fuel_used(&self) -> u32 {
        self.events.len() as u32
    }

    /// Stable version 1 format. Source identifiers are validated ASCII tokens;
    /// integer and boolean values use their canonical Rust decimal/text form.
    /// No platform-specific newline, timestamps, addresses or Debug output.
    pub fn canonical_text(&self) -> String {
        let mut result = format!("TINROOF-TRACE 1 fuel={}\n", self.fuel_limit);
        for event in &self.events {
            writeln!(result, "{} {} {} {}", event.pc, event.remaining_fuel,
                event.knowledge_count, event.instruction.text()).expect("String write");
        }
        result
    }
}

pub(crate) struct Execution {
    pub(crate) receipt: Receipt,
    pub(crate) trace: Trace,
}

#[derive(Debug)]
pub(crate) enum EngineError {
    InvalidFuelLimit,
    FuelExhausted { required: u32, provided: u32 },
    Policy(String),
}

impl EngineError {
    pub(crate) fn message(self) -> String {
        match self {
            Self::InvalidFuelLimit => "invalid fuel limit".into(),
            Self::FuelExhausted { required, provided } =>
                format!("fuel exhausted: required {required}, provided {provided}"),
            Self::Policy(message) => message,
        }
    }
}

/// Shared execution engine for legacy and preflight-authorized scoped entry
/// points. All effects stay in a private map until a complete successful return.
/// Fuel is charged for every instruction, including intent and declarations.
pub(crate) fn run(
    program: &Program,
    approved_intent: &str,
    grants: &BTreeSet<String>,
    evidence_ids: &BTreeSet<String>,
    fuel_limit: u32,
) -> Result<Execution, EngineError> {
    if fuel_limit > MAX_FUEL {
        return Err(EngineError::InvalidFuelLimit);
    }
    let plan = lower(program);
    let required = plan.instructions().len() as u32;
    if required > fuel_limit {
        return Err(EngineError::FuelExhausted { required, provided: fuel_limit });
    }
    let mut knowledge = BTreeMap::new();
    let mut events = Vec::with_capacity(plan.instructions().len());
    let mut remaining = fuel_limit;
    for (pc, instruction) in plan.0.into_iter().enumerate() {
        remaining -= 1; // Entire plan was admitted above.
        let assignment = match &instruction {
            Instruction::BindIntent(id) => {
                if id != approved_intent {
                    return Err(EngineError::Policy("intent mismatch".into()));
                }
                None
            }
            Instruction::CheckRequirement(cap) => {
                if !grants.contains(cap) {
                    return Err(EngineError::Policy(format!("denied: {cap}")));
                }
                None
            }
            Instruction::Declare { .. } => None, // Static parser validates types.
            Instruction::WriteFact { key, value, evidence } => {
                check_write(grants, evidence_ids, Some(evidence))?;
                Some((key.clone(), Knowledge::Recorded { value: value.clone(), evidence: evidence.clone() }))
            }
            Instruction::WriteTyped { key, value, evidence } => {
                check_write(grants, evidence_ids, Some(evidence))?;
                Some((key.clone(), Knowledge::Typed { value: value.clone(), evidence: evidence.clone() }))
            }
            Instruction::WriteUnknown(key) => {
                check_write(grants, evidence_ids, None)?;
                Some((key.clone(), Knowledge::Unknown))
            }
        };
        if let Some((key, value)) = assignment {
            if knowledge.insert(key, value).is_some() {
                return Err(EngineError::Policy("duplicate knowledge key".into()));
            }
        }
        events.push(TraceEvent {
            pc, instruction, remaining_fuel: remaining, knowledge_count: knowledge.len(),
        });
    }
    Ok(Execution {
        receipt: Receipt { intent: approved_intent.into(), knowledge },
        trace: Trace { fuel_limit, events },
    })
}

fn check_write(
    grants: &BTreeSet<String>,
    evidence_ids: &BTreeSet<String>,
    evidence: Option<&String>,
) -> Result<(), EngineError> {
    if !grants.contains("record") {
        return Err(EngineError::Policy("denied: record".into()));
    }
    if let Some(id) = evidence {
        if !evidence_ids.contains(id) {
            return Err(EngineError::Policy("unknown evidence".into()));
        }
    }
    Ok(())
}
