package dev.oreslang.runtime;

import java.util.Arrays;
import java.util.HashSet;
import java.util.HexFormat;
import java.util.concurrent.Callable;
import java.util.concurrent.Executors;
import java.util.concurrent.Future;
import java.util.concurrent.TimeUnit;
import java.util.ArrayList;

/** Standalone trusted-host test, not guest, FIPS or zeroization evidence. */
public final class AeadLifecycleHarness {
    private static void require(boolean value) {
        if (!value) throw new AssertionError("AEAD lifecycle");
    }
    private static void rejectsClosed(Runnable operation) {
        try { operation.run(); } catch (IllegalStateException expected) { return; }
        throw new AssertionError("closed handle accepted");
    }
    private static void run(int algorithm) throws Exception {
        byte[] aad = {1, 2};
        byte[] plaintext = {3, 4, 5};
        try (AeadPrimitives.Key key = AeadPrimitives.generateKey(algorithm)) {
            var pool = Executors.newFixedThreadPool(8);
            try {
                var jobs = new ArrayList<Callable<String>>();
                for (int i = 0; i < 512; i++) {
                    jobs.add(() -> {
                        var sealed = key.seal(aad, plaintext);
                        require(Arrays.equals(plaintext, key.open(sealed.nonce(), aad, sealed.ciphertext())));
                        return HexFormat.of().formatHex(sealed.nonce());
                    });
                }
                var nonces = new HashSet<String>();
                for (Future<String> f : pool.invokeAll(jobs, 60, TimeUnit.SECONDS)) {
                    require(nonces.add(f.get()));
                }
                require(nonces.size() == 512);
                var sealed = key.seal(aad, plaintext);
                byte[] bad = sealed.ciphertext();
                bad[bad.length - 1] ^= 1;
                try {
                    key.open(sealed.nonce(), aad, bad);
                    throw new AssertionError("tampering accepted");
                } catch (AeadPrimitives.AuthenticationException expected) {
                    require("authentication failed".equals(expected.getMessage()));
                }
                key.close();
                key.close();
                rejectsClosed(() -> key.seal(aad, plaintext));
                rejectsClosed(() -> key.open(sealed.nonce(), aad, sealed.ciphertext()));
            } finally {
                pool.shutdownNow();
                require(pool.awaitTermination(10, TimeUnit.SECONDS));
            }
        }
    }
    public static void main(String[] args) throws Exception {
        run(AeadPrimitives.AES_256_GCM);
        run(AeadPrimitives.CHACHA20_POLY1305);
        System.out.println("HOST_ONLY: 1024 concurrent-client AEAD round trips, nonce uniqueness, tamper rejection and close");
    }
}
