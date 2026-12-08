import java.math.BigInteger;
import java.util.List;

/** Independent scalar model: values 1 and 2 stand for distinct immutable digests. */
public final class QuorumAcceptorReference {
    private record State(long promise, long ballot, int value) {}
    private record Outcome(int code, State state) {}
    // 0 admitted, 1 invalid snapshot, 2 zero ballot, 3 stale ballot, 4 conflict.
    private static Outcome apply(State s, long b, int value) {
        if ((s.ballot == 0) != (s.value == 0) || Long.compareUnsigned(s.ballot, s.promise) > 0)
            return new Outcome(1, s);
        if (b == 0) return new Outcome(2, s);
        if (Long.compareUnsigned(b, s.promise) < 0) return new Outcome(3, s);
        if (value == 0) return new Outcome(0, new State(b, s.ballot, s.value));
        if (s.ballot == b && s.value != value) return new Outcome(4, s);
        return new Outcome(0, new State(b, b, value));
    }
    private static BigInteger unsigned(long x) {
        return new BigInteger(Long.toUnsignedString(x));
    }
    private static Outcome oracle(State s, long b, int value) {
        BigInteger p = unsigned(s.promise), old = unsigned(s.ballot), next = unsigned(b);
        boolean valid = (old.signum() == 0 && s.value == 0) ||
                (old.signum() > 0 && s.value > 0 && old.compareTo(p) <= 0);
        if (!valid) return new Outcome(1, s);
        if (next.signum() == 0) return new Outcome(2, s);
        if (next.compareTo(p) < 0) return new Outcome(3, s);
        if (value != 0 && old.equals(next) && s.value != value) return new Outcome(4, s);
        return new Outcome(0, value == 0 ? new State(b, s.ballot, s.value) : new State(b, b, value));
    }
    public static void main(String[] args) {
        List<Long> values = List.of(0L, 1L, 2L, (1L << 53) - 1, (1L << 53) + 1,
                Long.MAX_VALUE, Long.MIN_VALUE, -2L, -1L);
        int[] counts = new int[5];
        for (long promise : values) for (long accepted : values) for (int oldValue = 0; oldValue < 3; oldValue++) {
            State s = new State(promise, accepted, oldValue);
            for (long request : values) for (int newValue = 0; newValue < 3; newValue++) {
                Outcome actual = apply(s, request, newValue), expected = oracle(s, request, newValue);
                if (!actual.equals(expected)) throw new AssertionError("unsigned admission mismatch");
                counts[actual.code()]++;
            }
        }
        int total = java.util.Arrays.stream(counts).sum();
        System.out.printf("cases=%d admitted=%d invalid=%d zero=%d stale=%d conflict=%d%n",
                total, counts[0], counts[1], counts[2], counts[3], counts[4]);
    }
}
