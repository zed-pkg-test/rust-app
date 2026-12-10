import dev.atto.runtime.memory.MultiPoolReservationLedgerV1;
import java.math.BigInteger;
import java.util.Arrays;

/** Matches the LLVM three-pool corpus; BigInteger is independent of headroom subtraction. */
public final class CrossPoolU64Parity {
    static void need(boolean b) { if (!b) throw new AssertionError("cross-pool parity"); }
    static BigInteger wide(long n) { return new BigInteger(Long.toUnsignedString(n)); }
    static void usage(MultiPoolReservationLedgerV1 l, long[] expected) {
        long[] actual = new long[3];
        need(l.snapshot_into(actual) && Arrays.equals(actual, expected));
    }
    public static void main(String[] args) {
        long[] vals = {0, 1, -2, -1};
        boolean[] all = {true, true, true};
        long[] zeros = new long[3];
        int cases=0, accepted=0, denied=0, zero=0;
        for (long a:vals) for (long b:vals) for (long c:vals) {
            long[] cap = {a,b,c};
            for (int mask=0;mask<8;mask++) {
                long[] peer = new long[3];
                for (int i=0;i<3;i++) if ((mask&(1<<i))!=0) peer[i]=cap[i];
                for (int code=0;code<125;code++) {
                    var l = new MultiPoolReservationLedgerV1(cap,2);
                    long p = l.reserve(all,peer); need(p!=0);
                    long[] amounts = new long[3], expect=peer.clone();
                    boolean[] selected = new boolean[3];
                    boolean any=false, fit=true; int x=code;
                    for(int i=0;i<3;i++,x/=5) {
                        int d=x%5; selected[i]=d!=0; any|=selected[i];
                        // Poison absent components so accidentally charging them is observable.
                        amounts[i]=d==0?-1:vals[d-1];
                        if(!selected[i]) continue;
                        BigInteger sum=wide(peer[i]).add(wide(amounts[i]));
                        if(sum.compareTo(wide(cap[i]))>0) fit=false;
                        else expect[i]=sum.longValue();
                    }
                    long r=l.reserve(selected,amounts); need((r!=0)==(any&&fit));
                    if(r!=0) {
                        accepted++; if(Arrays.equals(expect,peer))zero++;
                        usage(l,expect); need(l.reserve(all,zeros)==0); usage(l,expect);
                        need(l.acknowledge_reclaim(r)); need(!l.acknowledge_reclaim(r));
                    } else { denied++; usage(l,peer); }
                    usage(l,peer); need(l.acknowledge_reclaim(p)); usage(l,zeros); cases++;
                }
            }
        }
        need(cases==64000&&accepted==10136&&denied==53864&&zero==3584);
        System.out.printf("JAVA_CROSS_POOL_PASS cases=%d accepted=%d denied=%d zero_admissions=%d%n",cases,accepted,denied,zero);
    }
}
