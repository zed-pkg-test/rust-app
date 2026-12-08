set -euo pipefail
test "$(git rev-parse HEAD)" = "$EXPECTED"
git log -1 --format='SOURCE_HEAD_TREE %H %T'
test "$(git hash-object tests/growing-array-corpus-v1.mjs)" = f37457b6e6f25c73e6927a9cd8ae471aa7f8d329
cargo build --locked --bin orescranelift
node tests/growing-array-host-oracle-v1.mjs "$PWD/target/debug/orescranelift" | tee "$RUNNER_TEMP/oracle.log"
grep -Fx 'HOST_ARRAY_SHARED_ORACLE_PASS fixtures=16 cases=1056 calls=2112 rejects=5 default_reject=1' "$RUNNER_TEMP/oracle.log"
git diff --exit-code HEAD --
