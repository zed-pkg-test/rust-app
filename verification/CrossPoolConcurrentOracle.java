import dev.atto.runtime.memory.MultiPoolReservationLedgerV1;
import java.math.BigInteger;
import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.AtomicLong;

/** Bounded history checking of the actual vector ledger and its opaque token namespace. */
public final class CrossPoolConcurrentOracle {
    static final int W=3, N=24, RES=0, REF=1, READ=2;
    record Event(int kind,int token,boolean[] selected,long[] amounts,long start,long end,boolean ok,long[] value) {}
    record Key(int done,int live) {}
    static void need(boolean b){if(!b)throw new AssertionError("vector oracle");}
    static BigInteger wide(long n){return new BigInteger(Long.toUnsignedString(n));}
    static boolean linearizable(Event[] es,long[] caps){
        int[] pred=new int[N];
        BigInteger[][] charges=new BigInteger[N][3];
        for(int i=0;i<N;i++){
            for(int p=0;p<3;p++)charges[i][p]=es[i].kind==RES&&es[i].selected[p]?wide(es[i].amounts[p]):BigInteger.ZERO;
            for(int j=0;j<N;j++)if(es[j].end<es[i].start)pred[i]|=1<<j;
        }
        return search(es,Arrays.stream(caps).mapToObj(CrossPoolConcurrentOracle::wide).toArray(BigInteger[]::new),pred,charges,0,0,new HashSet<>());
    }
    static boolean search(Event[] es,BigInteger[] caps,int[] pred,BigInteger[][] charges,int done,int live,Set<Key> failed){
        if(done==(1<<N)-1)return live==0;
        var key=new Key(done,live);if(failed.contains(key))return false;
        BigInteger[] used={BigInteger.ZERO,BigInteger.ZERO,BigInteger.ZERO};
        for(int i=0;i<N;i++)if((live&(1<<i))!=0)for(int p=0;p<3;p++)used[p]=used[p].add(charges[i][p]);
        for(int i=0;i<N;i++)if((done&(1<<i))==0&&(pred[i]&~done)==0){
            Event e=es[i];int next=live;boolean ok;
            if(e.kind==RES){
                boolean any=false,fit=true;
                for(int p=0;p<3;p++){any|=e.selected[p];fit&=used[p].add(charges[i][p]).compareTo(caps[p])<=0;}
                ok=any&&fit&&Integer.bitCount(live)<2;if(ok)next|=1<<i;
            }else if(e.kind==REF){ok=e.token>=0&&(live&(1<<e.token))!=0;if(ok)next&=~(1<<e.token);}
            else{ok=true;boolean same=true;for(int p=0;p<3;p++)same&=used[p].equals(wide(e.value[p]));if(!same)continue;}
            if(ok==e.ok&&search(es,caps,pred,charges,done|(1<<i),next,failed))return true;
        }
        failed.add(key);return false;
    }
    public static void main(String[] args)throws Exception{
        int rounds=256;long admits=0,refunds=0,denied=0,reads=0,overlaps=0;var seen=new HashSet<Long>();
        long[] boundary={0,1,Long.MAX_VALUE,Long.MIN_VALUE,-2,-1};
        try(var pool=Executors.newFixedThreadPool(W)){
            for(int round=0;round<rounds;round++){
                final int profile=round;
                long[] caps={boundary[round%6],boundary[(round/6)%6],boundary[(round/36)%6]};
                var l=new MultiPoolReservationLedgerV1(caps,2);var other=new MultiPoolReservationLedgerV1(new long[]{1,1,1},1);
                long outsider=other.reserve(new boolean[]{true,true,true},new long[]{1,1,1});need(outsider!=0&&seen.add(outsider));
                var events=new Event[N];var tokens=new long[N];var clock=new AtomicLong();var barrier=new CyclicBarrier(W);
                var tasks=new ArrayList<Future<?>>();
                for(int w=0;w<W;w++){
                    final int worker=w;
                    tasks.add(pool.submit(()->{
                        for(int phase=0;phase<8;phase++){
                            barrier.await(10,TimeUnit.SECONDS);
                            int id=phase*W+worker,kind=(phase==0||phase==4)?RES:(phase==1||phase==6)?READ:REF;
                            boolean[] selected={true,worker!=1,worker!=2};long[] amounts=new long[3];
                            if(worker!=0)for(int p=0;p<3;p++)amounts[p]=boundary[(profile+worker+p+phase)%6];
                            if(phase==4&&worker==2)Arrays.fill(selected,false);
                            int token=-1;long actualToken=0;
                            if(kind==REF){
                                if(phase==2){for(int j=0;j<W;j++)if(tokens[j]!=0){token=j;break;}}
                                else if(phase==3)token=worker;
                                else if(phase==5){if(worker==0)actualToken=outsider;else token=worker;}
                                else if(phase==7)token=4*W+worker;
                                if(token>=0){actualToken=tokens[token];if(actualToken==0)token=-1;}
                            }
                            long start=clock.incrementAndGet();boolean ok;long[] value=new long[3];
                            if(kind==RES){tokens[id]=l.reserve(selected,amounts);ok=tokens[id]!=0;}
                            else if(kind==REF)ok=l.acknowledge_reclaim(actualToken);
                            else ok=l.snapshot_into(value);
                            long end=clock.incrementAndGet();events[id]=new Event(kind,token,selected,amounts,start,end,ok,value);
                        }
                        return null;
                    }));
                }
                for(var t:tasks)t.get(15,TimeUnit.SECONDS);
                long[] used=new long[3];need(l.snapshot_into(used)&&Arrays.equals(used,new long[3]));
                need(other.snapshot_into(used)&&Arrays.equals(used,new long[]{1,1,1})&&other.acknowledge_reclaim(outsider));
                need(linearizable(events,caps));
                int winners=0;for(int i=2*W;i<3*W;i++)if(events[i].ok)winners++;need(winners==1);
                for(int i=0;i<N;i++){
                    Event e=events[i];if(e.kind==READ)reads++;else if(e.ok){if(e.kind==RES){admits++;need(seen.add(tokens[i]));}else refunds++;}else denied++;
                    for(int j=0;j<i;j++)if(e.start<events[j].end&&events[j].start<e.end)overlaps++;
                }
                // All reservations in phase 0 complete before the read phase.
                Event[] bad=events.clone();Event e=bad[W];long[] changed=e.value.clone();changed[0]^=1;
                bad[W]=new Event(READ,-1,e.selected,e.amounts,e.start,e.end,true,changed);need(!linearizable(bad,caps));
                // A second success for the competing refund is impossible.
                bad=events.clone();for(int i=2*W;i<3*W;i++)if(!bad[i].ok){e=bad[i];bad[i]=new Event(REF,e.token,e.selected,e.amounts,e.start,e.end,true,e.value);break;}
                need(!linearizable(bad,caps));
            }
        }
        need(admits==refunds&&reads==rounds*6&&seen.size()==admits+rounds);
        System.out.printf("JAVA_VECTOR_HISTORY_PASS histories=%d events=%d overlaps=%d admits=%d refunds=%d denials=%d reads=%d distinct_tokens=%d oracle_controls=%d%n",rounds,rounds*N,overlaps,admits,refunds,denied,reads,seen.size(),2*rounds);
    }
}
