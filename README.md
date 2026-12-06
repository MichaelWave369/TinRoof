# TinRoof

The Computational Collaborator's Language.

Operation Ferrum Ascension — First Motion. Rust-hosted experimental language
for explicit intent, bounded authority, knowledge provenance and uncertainty.

## Run

    cargo test
    cargo run --bin tinc -- check examples/first.tin

The CLI checks syntax and static semantics or prints an inspection-only plan. The library exposes a deterministic, in-memory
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

Phases 01–04 are implemented; phases 05–09 remain future work. Existing MIT license retained.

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
