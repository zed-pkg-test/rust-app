# Receipt identity and exhaustion horizons

**Status: bounded formal analysis; backend parity is not yet complete.**

The Java ledger currently issues nonzero monotonically increasing long tokens from one class-loader-wide AtomicLong. LLVM, Rust, JavaScript and .NET ledger variants use, or model, issuer/slot identity with a generation counter local to each reservation slot. These schemes are safe only under their own identity and exhaustion invariants; they do not have the same admission horizon.

## Abstract state

For the bounded comparison:

- limit is a small non-wrapping exhaustion limit.
- issued counts every successful global token issuance.
- r0 and r1 count completed reservation generations consumed by two local slots.
- a0 and a1 identify active reservations.
- The consistency invariant is r0 + r1 + active0 + active1 <= issued.
- An active slot must have a generation below the terminal generation.

The global issuer admits when the request is selected and fits, a slot is free, and issued < limit. The per-slot issuer admits when the request is selected and fits and at least one free slot has a nonterminal generation.

## Result

Under the consistency invariant, the admission predicates agree while the global issuer has headroom. A global token issuer therefore cannot be denied solely because a particular free slot has reached its local generation ceiling while the aggregate issuer remains below its limit.

At global exhaustion, however, a per-slot implementation can still admit through another slot with generation headroom. This is a real admission-horizon difference, not a token-format difference.

A backend claiming **strict cross-backend admission parity through exhaustion** must therefore adopt the same exhaustion policy, or expose a versioned resource profile whose limit and denial behavior are part of the conformance contract. Matching stale/foreign receipt rejection and exactly-once settlement is necessary but insufficient.

## Executed bounded reference

receipt_horizon_exhaustive.mjs enumerates limits 2 through 8 and all states satisfying the abstract consistency constraints:

- 5,320 valid states enumerated.
- 3,500 states with global headroom; zero admission mismatches.
- 749 valid selected/capacity-fit states with local admission headroom.
- 4,200 rejected request/state combinations.
- 356 states at global exhaustion where a per-slot implementation still has admission capacity.
- Seven fresh-state witnesses (one for each tested limit).

The independent enumeration is a bounded model check, not a proof of the Java memory model, AtomicLong CAS progress, native implementation refinement or 64-bit wraparound. The companion QF_LIA model has seven UNSAT safety queries and four SAT witnesses; its exact-head solver replay remains required.

## Backend disposition

| Backend | Current receipt model | Remaining parity work |
|---|---|---|
| Java | Class-loader-wide global monotone token | Choose and implement a shared exhaustion horizon |
| LLVM / C++ | Per-ledger, per-slot generation | Compare complete settlement and retirement behavior |
| Rust | Per-ledger, per-slot generation | Execute common exhaustion corpus |
| JavaScript | Per-ledger, per-slot generation and object identity | Verify event-loop/worker boundary assumptions |
| .NET | Per-ledger, per-slot generation; reference and value receipts | Qualify both receipt APIs through exhaustion |
| Forge / Cranelift | Shared native provider coverage | Independent hosted and generated-guest qualification |
| Wasm / Wasmtime | Separate host/guest contracts | Qualify issuer identity and exhaustion across host boundary |

No backend is certified by this abstract comparison alone.
