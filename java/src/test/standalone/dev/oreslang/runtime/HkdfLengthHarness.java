package dev.oreslang.runtime;

import java.util.Arrays;
import java.util.HexFormat;

/** Host-only reference checks over public RFC test data. */
public final class HkdfLengthHarness {
    private static void require(boolean condition) {
        if (!condition) throw new AssertionError("HKDF length/prefix invariant");
    }
    public static void main(String[] args) {
        var hex = HexFormat.of();
        byte[] ikm = new byte[22];
        Arrays.fill(ikm, (byte) 0x0b);
        byte[] salt = hex.parseHex("000102030405060708090a0b0c");
        byte[] info = hex.parseHex("f0f1f2f3f4f5f6f7f8f9");
        byte[] known = hex.parseHex("3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865");
        byte[] full = HkdfSha256.derive(ikm, salt, info, 8160);
        require(Arrays.equals(known, Arrays.copyOf(full, known.length)));
        for (int n = 1; n <= full.length; n++) {
            byte[] output = HkdfSha256.derive(ikm, salt, info, n);
            require(output.length == n && Arrays.equals(output, Arrays.copyOf(full, n)));
        }
        for (int n : new int[] {Integer.MIN_VALUE, -1, 0, 8161, Integer.MAX_VALUE}) {
            try {
                HkdfSha256.derive(ikm, salt, info, n);
                throw new AssertionError("invalid output length accepted");
            } catch (IllegalArgumentException expected) { /* expected */ }
        }
        require(Arrays.equals(known, HkdfSha256.derive(ikm, salt, info, 42)));
        System.out.println("HOST_ONLY: 8160 output lengths/prefixes, 5 negative bounds, RFC5869 known answer PASS");
    }
}
