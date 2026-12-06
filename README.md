# TinRoof

The Computational Collaborator's Language.

Operation Ferrum Ascension — First Forge. Rust-hosted experimental language
for explicit intent, bounded authority, knowledge provenance and uncertainty.

## Run

    cargo test
    cargo run --bin tinc -- check examples/first.tin

The CLI checks syntax and static semantics or prints an inspection-only plan or standalone Rust source. The library exposes a deterministic, in-memory
interpreter requiring host-supplied authorization and evidence identifiers.
No shell, network or filesystem effects are available to programs.

See [language specification](spec/language.md). This is a research prototype,
not a production security boundary. Vibe remains independent.

## Roadmap

1. First Spark: grammar and parser
2. First Thought: richer semantic types
3. First Boundary: scoped capabilities
4. First Motion: deterministic runtime
5. First Forge: Rust lowering
6. First Memory: durable checkpoints
7. First Agreement: verified Vibe adapter
8. First Chorus: collaboration
9. First Ascension: PhiOS integration

Phases 01–05 are implemented; phases 06–09 remain future work. Existing MIT license retained.

## Phase 03: First Boundary

Run the synthetic trusted-host example:

    cargo run --example boundary

The new authority module binds a single-use in-memory grant to an authenticated
subject, the exact validated program, exact operation/key scopes, an evidence
allowlist, a validity window and an operation budget. Preview does not consume
authority; successful execution consumes the grant, and revocation blocks
execution. The legacy coarse interpreter remains for compatibility; a scoped
host must not fall back to it after refusal. Host authentication, durable
anti-replay, signature verification and external side effects remain out of scope.

See [First Boundary](spec/language.md#first-boundary--scoped-host-authorization).

## Phase 04: First Motion

    cargo run --bin tinc -- plan examples/motion.tin
    cargo run --example motion

The shared instruction engine lowers validated source to six deterministic
instruction variants. `execute_traced` enforces First Boundary, charges a
separate fuel budget (one per instruction), and returns a receipt with the
actual execution trace. No execution or partial results on fuel exhaustion.
The CLI plan command is inspection only. Versioned canonical trace text is
tested against a golden fixture and independent fresh-grant replay.
See [First Motion](spec/language.md#first-motion--deterministic-instruction-engine).

## Phase 05: First Forge

    cargo run --bin tinc -- emit-rust examples/forge.tin > candidate.rs
    rustc --edition=2021 candidate.rs -o candidate
    ./candidate 13
    cargo test --test forge

The commands above illustrate a POSIX shell with Rust installed; on Windows
the executable is candidate.exe (save emitted source as UTF-8).
The compiler emits standalone, dependency-free Rust from validated plans.
The generated program computes a sorted knowledge map and instruction trace
using native Rust operations, without the TinRoof interpreter or host grants.
It emits only an **untrusted candidate**, never an authorized receipt.
`authority::verify_native` repeats exact grant preflight, runs the reference
interpreter and checks all candidate bytes before consuming the grant.
It does not execute external binaries. A matching candidate is semantic
parity, not proof of execution or identity. No native speedup is claimed:
verification still runs the interpreter. The test suite compiles emitted Rust
and runs it on Linux, macOS and Windows, including fuel and parity refusals.
See [First Forge](spec/language.md#first-forge--native-rust-candidate-backend).
