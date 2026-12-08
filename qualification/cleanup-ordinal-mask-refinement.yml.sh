set -euo pipefail
test "$(git rev-parse HEAD)" = "$EXPECTED_HEAD"
test -z "$(git status --porcelain --untracked-files=all)"
git log -1 --format='SOURCE_HEAD_TREE %H %T'
test "$(git hash-object src/cleanup_capture_map.rs)" = "$(git rev-parse HEAD:src/cleanup_capture_map.rs)"
rustc --version
flags=()
if [ "$OPT" = optimized ]; then flags=(-O); fi
rustc --edition=2024 -D warnings --test -C overflow-checks=yes "${flags[@]}" src/cleanup_capture_map.rs -o "$RUNNER_TEMP/host-tests"
timeout 180s "$RUNNER_TEMP/host-tests" --nocapture | tee "$RUNNER_TEMP/host.log"
grep -E '^test result: ok\. 3 passed; 0 failed; 0 ignored;' "$RUNNER_TEMP/host.log"
grep -F 'test tests::full_width_and_reverse_drop_do_not_wrap ... ok' "$RUNNER_TEMP/host.log"
grep -Fx 'CRANELIFT_CAPTURE_MAP_PARITY cases=1253543' "$RUNNER_TEMP/host.log"
test "$(git hash-object formal/cleanup-mask-equivalence-v1.smt2)" = fd9f7aa05dbf631cd6930c434f9670b5552e3126
sudo apt-get update -qq
sudo apt-get install -y --no-install-recommends z3
timeout 60s z3 -smt2 formal/cleanup-mask-equivalence-v1.smt2 > "$RUNNER_TEMP/proof.log"
printf '%s\n' unsat unsat sat sat | diff - "$RUNNER_TEMP/proof.log"
test "$(grep -Fxc 'CLEANUP_TRANSITIONS_PASS states=2145 init=2080 drop=2080' "$RUNNER_TEMP/host.log")" = 1
test "$(git hash-object formal/cleanup-ordinal-transition-v1.smt2)" = 5691a79f5d729b0e67c54e41d128dfb316c123a0
timeout 60s z3 -smt2 formal/cleanup-ordinal-transition-v1.smt2 > "$RUNNER_TEMP/transitions.log" 2> "$RUNNER_TEMP/transitions.err"
test ! -s "$RUNNER_TEMP/transitions.err"
printf '%s\n' unsat unsat unsat unsat unsat unsat sat sat sat sat | diff - "$RUNNER_TEMP/transitions.log"
test -z "$(git status --porcelain --untracked-files=all)"
test "$(git rev-parse HEAD)" = "$EXPECTED_HEAD"
echo ACTUAL_HOST_REFINEMENT_PASS
