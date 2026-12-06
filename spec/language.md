# TinRoof 0.1 experimental grammar

One statement per line; blank lines and full-line # comments ignored.
Tokens are separated by ASCII whitespace. Identifiers are 1–64 ASCII letters, digits, underscores or hyphens.

    program = intent, { statement }
    intent = "intent", identifier
    statement = "require", identifier
              | "record", identifier, identifier, "evidence", identifier
              | "unknown", identifier

Exactly one leading intent. Source limit 65536 bytes; 1024 statements.
The trusted host supplies an approved intent, grants and evidence identifiers.
A require statement checks a grant; it never creates one. Record and unknown
require the record grant. Duplicate keys fail. Execution returns an in-memory
receipt only after all statements succeed. There are no external effects.
Evidence identifiers are references, not validated factual claims.
No signature, persistent memory, Vibe adapter or Rust lowering exists yet.

## First Thought extension

    declare KEY bool|int|symbol
    typed KEY bool|int|symbol VALUE evidence ID

Declarations precede assignment. Each declared key must receive exactly one typed value or explicit unknown. Integers are signed 64-bit; booleans are true or false; symbols follow identifier rules. Legacy record cannot assign declared keys. Static validation rejects duplicate assignments before execution. Unknown retains no value; declared type is checked statically but not stored in the receipt. Host authority and evidence checks remain mandatory. No factual truth verification is implied.

## First Boundary — scoped host authorization

No new source syntax grants authority. Hosted execution uses
`authority::Grant::new` with a validated program and a trusted host's explicit
`GrantSpec`, then `authority::execute_scoped`. The grant binds the complete
validated AST (including intent, statement order, literals and evidence IDs),
not source bytes; comments and whitespace may change without changing the AST.

| Source statement | Required host scope |
| --- | --- |
| intent / declare | No operation; validated AST binding still applies |
| require CAP | Require(CAP) |
| record KEY ... / typed KEY ... | Record(KEY), and an allowed evidence ID |
| unknown KEY | Unknown(KEY) |

Scope resources are exact, case-sensitive identifiers with no wildcards or
inheritance. Requiring record does not grant permission to write any key.
A record scope does not grant permission to mark uncertainty, or vice versa.
Each scope check consumes one unit of the operation budget, including repeated
requirements, but declarations and intent do not. Budget is checked before
interpretation. The maximum budget is 1024. An empty scope set is deny-by-default
for all operations. Host-provided integer ticks use a half-open validity window
[not_before, expires_at). The authenticated subject must match exactly.

Preview is read-only and non-consuming; execution repeats the complete check.
Every failure returns no receipt and leaves a usable active grant unconsumed.
Only a successful execution spends the particular grant object, and revocation
is terminal. The receipt records grant ID, subject, tick, ordered operations
and the underlying deterministic knowledge receipt.

Trust boundary: the host authenticates subjects, approves the AST, chooses
scopes, supplies the clock and issues unique grants. No durable/global replay
prevention, real authentication, trusted clock, signatures, evidence truth
verification or external sandbox is implemented. A new grant object can be
issued with the same ID by the host. The original coarse execute API remains
for compatibility; a scoped host must never fall back to it after a denial.
The CLI does not execute programs. No Vibe or PhiOS integration.

## First Motion — deterministic instruction engine

The validated AST lowers in source order to a private-construction plan with six
instruction variants: BindIntent, CheckRequirement, Declare, WriteFact,
WriteTyped, WriteUnknown. Public plan inspection cannot execute or issue grants.
The shared interpreter uses the same engine for legacy and scoped execution.
No grammar extensions, jumps, loops, system calls or external effects.

`authority::execute_traced(program, subject, now, grant, fuel_limit)` repeats
the full scoped preflight before entering the engine. Fuel is distinct from
the grant's operation budget: **every** instruction (including intent and
declarations) costs one unit. Fuel is a host-selected integer from 0 to 1024.
Insufficient fuel is rejected before execution, and returns neither a partial
receipt nor a partial trace; an active grant remains unspent. A successful run
spends the same grant object, whether using execute_scoped or execute_traced.
Compatibility entry points use the maximum fuel and discard the trace.

A successful trace contains the actual executed instruction, zero-based
program counter, post-instruction remaining fuel, and post-instruction count
of knowledge entries. The declaration type is visible in the trace even for
an unknown assignment; the legacy knowledge receipt schema is unchanged.

Version 1 text formats are UTF-8 (ASCII payload), LF-delimited, with a trailing
LF, exactly one space between fields, and canonical decimal integers:

    TINROOF-PLAN 1
    PC INSTRUCTION
    ...

    TINROOF-TRACE 1 fuel=N
    PC REMAINING_FUEL KNOWLEDGE_COUNT INSTRUCTION
    ...

The instruction syntax uses the existing grammar, with canonical bool/int
literals. The identical validated plan and fuel limit produce identical trace
bytes on authorized successful runs; different inputs need not match. Trace
bytes are not signed, do not authenticate issuance or prove factual truth,
and are not accepted as authority to execute. Trace records expose source
literals and evidence IDs and should be handled accordingly. No durable
replay, checkpoint/resume or portable trace parser is implemented yet.

`tinc plan FILE.tin` prints the validated instruction plan without execution.
The synthetic `cargo run --example motion` demonstrates fuel refusal, two
independently issued in-memory grants with identical trace bytes, and refusal
to reuse a spent object.
