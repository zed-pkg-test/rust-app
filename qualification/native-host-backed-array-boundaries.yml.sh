set -euo pipefail
test "$(git rev-parse HEAD)" = "$EXPECTED"
git log -1 --format='SOURCE_HEAD_TREE %H %T'
cargo build --locked --bin orescranelift
compiler="$PWD/target/debug/orescranelift"
python3 - "$RUNNER_TEMP" <<'PY'
import pathlib, sys
root = pathlib.Path(sys.argv[1])
for count in (16,17):
    ops = ['v.add(100);','v.set(0,-9223372036854775808);']
    ops.extend(f'v.add({100+i});' for i in range(1,count))
    ops.extend(['v.set(15,9223372036854775807);','stdio.println(v.get(chosen));','stdio.println(v.get(0));','stdio.println(v.get(15));','stdio.println(v.size);'])
    source = 'fnc index():int{return 0;} pub fnc main():void{let mut Array<int> v = new Array<int>(); val int chosen=index(); '+ ' '.join(ops)+' return;}'
    (root / f'full-{count}.atto').write_text(source)
PY
for count in 16 17; do
  "$compiler" emit-growing-array-host-backed-v1 "$RUNNER_TEMP/full-$count.atto" > "$RUNNER_TEMP/full-$count.o"
  nm -g "$RUNNER_TEMP/full-$count.o" | grep -E ' T atto_growing_array_host_run$'
  test "$(nm -u "$RUNNER_TEMP/full-$count.o" | sed 's/^[[:space:]]*//')" = 'U atto_sequence_print_i64'
  if test "$count" = 16; then
    expected='HOST_ARRAY_FULL_PASS count=16 runs=3856 success=8 index_denials=8 budget_denials=3840 invalid=12'
  else
    expected='HOST_ARRAY_FULL_PASS count=17 runs=3856 success=0 index_denials=0 budget_denials=3856 invalid=12'
  fi
  for opt in 0 2; do
    g++ -std=c++20 -O"$opt" -Wall -Wextra -Werror verification/growing-array-host-backed-boundaries.cpp "$RUNNER_TEMP/full-$count.o" -o "$RUNNER_TEMP/full-$count-$opt"
    "$RUNNER_TEMP/full-$count-$opt" "$count" | tee "$RUNNER_TEMP/full-$count-$opt.log"
    grep -Fx "$expected" "$RUNNER_TEMP/full-$count-$opt.log"
  done
  clang++ -std=c++20 -O1 -g -Wall -Wextra -Werror -fsanitize=address,undefined -fno-sanitize-recover=all verification/growing-array-host-backed-boundaries.cpp "$RUNNER_TEMP/full-$count.o" -o "$RUNNER_TEMP/full-$count-san"
  "$RUNNER_TEMP/full-$count-san" "$count" | tee "$RUNNER_TEMP/full-$count-san.log"
  grep -Fx "$expected" "$RUNNER_TEMP/full-$count-san.log"
  if "$compiler" emit-object "$RUNNER_TEMP/full-$count.atto" > "$RUNNER_TEMP/denied-$count.o"; then exit 1; fi
  test ! -s "$RUNNER_TEMP/denied-$count.o"
done
git diff --exit-code HEAD --
