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
