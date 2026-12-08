set -euo pipefail
test "$(git rev-parse HEAD)" = "$EXPECTED_HEAD"
test -z "$(git status --porcelain --untracked-files=all)"
git log -1 --format='SOURCE_HEAD_TREE %H %T'
test "$(git hash-object src/cleanup_capture_map.rs)" = "$(git rev-parse HEAD:src/cleanup_capture_map.rs)"
rustc --version
flags=()
if test "$MODE" = optimized; then flags+=(-O); else test "$MODE" = debug; fi
rustc --edition=2021 --test -D warnings -C overflow-checks=yes "${flags[@]}" src/cleanup_capture_map.rs -o "$RUNNER_TEMP/actual-refinement"
timeout 180s "$RUNNER_TEMP/actual-refinement" --nocapture | tee "$RUNNER_TEMP/actual-refinement.log"
test "$(grep -Fxc 'CRANELIFT_CAPTURE_MAP_PARITY cases=1253543' "$RUNNER_TEMP/actual-refinement.log")" = 1
grep -E '^test result: ok\. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out' "$RUNNER_TEMP/actual-refinement.log"
grep -Fx 'test tests::full_width_and_reverse_drop_do_not_wrap ... ok' "$RUNNER_TEMP/actual-refinement.log"
test "$(grep -Fxc 'CLEANUP_TRANSITIONS_PASS states=2145 init=2080 drop=2080' "$RUNNER_TEMP/actual-refinement.log")" = 1
test -z "$(git status --porcelain --untracked-files=all)"
test "$(git rev-parse HEAD)" = "$EXPECTED_HEAD"
git log -1 --format='SOURCE_HEAD_TREE_AFTER %H %T'
echo "ACTUAL_RUST_REFINEMENT_PASS MODE=$MODE"
