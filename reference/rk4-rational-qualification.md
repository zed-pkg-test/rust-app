# Exact rational guest qualification

The previous five-lane matrix failed at Rust compiler revision `5442b9bcb8a5dba7538aed5652e532121faca39e`: 55 Rust compilation errors (missing parser/lexer interfaces and incomplete exhaustive matches). This is a compiler build regression, not a failed numerical assertion. Preserve the failing evidence: https://github.com/chapter-publishing-test/product-chptr-cli-ci/actions/runs/49219159510/job/151416532639.

JS, Forge, LLVM and the independent Rust revision `49e45fef4cbb3f2a3dee2ae593aa9a5e7bc9ad12` all executed the same 22 scalar cases plus the wrong-coefficient control with matching source digests. The nonbuilding historical Rust pin is explicitly superseded by a current-main candidate, not counted as passing. Both Rust lanes remain required, and the new revision must execute the full guest suite before merging. No claim of full numerical solver or actor parity.

## Independently qualified additional Rust pin

Public revision `a552a2e2d08c2e089bc8d99195be06119a2c3a9a`, tree `dca3ab1735400e0b1b3604a1f70e38cea691d214`, built with `cargo build --locked --bin attoc` and passed the 22 exact guest cases plus the wrong-coefficient control, source digest `911ea5d5d520152a060dfec0a8748dedb4e0223b104fe4f499c3c3601d4a02af`. Carrier run 49220612020 independently executed the exact public fixture. The previous historical failure is still retained as evidence and is not a successful lane. All six positive lanes must pass before promotion. This remains scalar guest qualification only.
