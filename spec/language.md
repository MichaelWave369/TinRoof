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
No signature, persistent memory or Vibe adapter exists yet.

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

## First Forge — native Rust candidate backend

No new language syntax is introduced. `forge::emit_rust(&Program)` and
`tinc emit-rust FILE.tin` deterministically emit a standalone Rust 2021
executable from the validated instruction plan. There are no third-party
dependencies or interpreter calls in the generated source. Source identifiers
and symbols are quoted data literals, not Rust identifiers or executable
fragments. Integer and boolean literals are typed Rust values. The generated
program executes straight-line writes into a native sorted map, decrementing
fuel and recording actual knowledge counts for each instruction. Intent is
bound as a literal; requirements and declarations are traced but the kernel
does not authorize them. Source validation and the host verifier remain
mandatory. The emitted kernel takes a single decimal u32 fuel argument and
refuses insufficient or excessive fuel before executing, with nonzero exit
status and no candidate on stdout. Malformed arguments also fail.

The native candidate wire format is UTF-8 with ASCII payload and LF line
endings, one final LF, no additional whitespace. It includes the intent,
knowledge count, all knowledge entries sorted lexicographically by key
(case-sensitive ASCII), then the complete First Motion canonical trace:

    TINROOF-NATIVE-CANDIDATE 1
    intent first-forge
    knowledge 1
    typed count int -42 evidence demo-evidence
    TINROOF-TRACE 1 fuel=3
    0 2 0 intent first-forge
    1 1 0 declare count int
    2 0 1 typed count int -42 evidence demo-evidence

Knowledge rows use the exact existing record, typed or unknown syntax.
The representation does not include grant IDs, subject or timestamps.
Equivalent validated ASTs emit identical Rust bytes. Identical plans and
fuel limits produce identical candidate bytes across supported platforms.

`authority::verify_native(program, subject, now, grant, fuel_limit, candidate)`
accepts candidate bytes, not source or an executable. It runs the same scoped
grant preflight and fuel checks as `execute_traced`, then the reference
interpreter. Only exact equality with the canonical candidate representation
consumes the grant; any mismatch returns `Denial::NativeMismatch`, without
a receipt or partial trace, and leaves an active grant unspent. Authorization
and fuel denials take precedence over mismatch. On success it returns the
interpreter's authoritative-in-process `TracedReceipt`, not a receipt parsed
from untrusted output. The normal scoped execution API is unchanged.

Trust boundary: native source and candidate content are inspection data, not
authority. Candidate bytes can be fabricated, so parity is not attestation,
proof that a binary ran, proof of identity, or evidence truth verification.
The library never compiles or launches code. Hosts must not treat an arbitrary
executable as safe, must not bypass scoped preflight, and must not fall back
to coarse legacy execution after denial. Compilation and process execution of
trusted, crate-emitted test fixtures are exercised in CI only; a production
compiler sandbox, native optimization, durable anti-replay, external effects,
Vibe and PhiOS integration remain outside this phase.
