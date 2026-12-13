package dev.oreslang.runtime;

import java.util.LinkedHashMap;
import java.util.List;
import java.util.IdentityHashMap;

/** HOST_ONLY exclusive registry. All handler and pooled admission uses this gate.
 * No callbacks run under the registry monitor. Settlement publication
 * shares the registry gate; physical return precedes logical refund.
 * Storage release drops owned references; it is not a GC or image-unload receipt. */
final class PoolRetirementRegistryV1 {
    static final class PoolToken { private PoolToken() {} }
    static final class PhysicalTicket { private PhysicalTicket() {} }
    private enum Phase { LIVE,CANCELLED,QUARANTINE }
    private final IdentityHashMap<PhysicalTicket,Phase> physical;
    private final int physical_capacity;
    private boolean physical_failed;
    private final ActorRetirementLedgerV1 ledger;
    private final LinkedHashMap<PoolToken,ActorPooledIoV1.Pool> pools=new LinkedHashMap<>();
    private final int max_pools;
    private final long max_storage;
    private long reserved;
    private boolean closed,retired;

    PoolRetirementRegistryV1(int max_pools,long max_storage,int obligations,long io_bytes){
        this(max_pools,max_storage,obligations,io_bytes,0);
    }
    PoolRetirementRegistryV1(int max_pools,long max_storage,int obligations,long io_bytes,int physical_capacity){
        if(physical_capacity<0||physical_capacity>4096)throw new IllegalArgumentException("physical bounds");
        this.physical_capacity=physical_capacity;
        physical=new IdentityHashMap<>(physical_capacity);
        if(max_pools<1||max_pools>4096||max_storage<1)throw new IllegalArgumentException("registry bounds");
        this.max_pools=max_pools;this.max_storage=max_storage;
        ledger=new ActorRetirementLedgerV1(obligations,io_bytes);
    }
    synchronized PoolToken register(int slots,int extent){
        if(closed)throw new IllegalStateException("registry closed");
        if(pools.size()==max_pools)throw new IllegalStateException("registry full");
        if(slots<1||slots>4096||extent<1||extent>(max_storage-reserved)/slots)
            throw new IllegalArgumentException("registry storage budget");
        var pool=new ActorPooledIoV1.Pool(slots,extent);
        var token=new PoolToken();
        pools.put(token,pool);reserved+=(long)slots*extent;
        return token;
    }
    synchronized ActorRetirementLedgerV1.Ticket begin_handler(){
        if(closed)throw new IllegalStateException("registry closed");
        return ledger.begin_handler();
    }
    synchronized void finish_handler(ActorRetirementLedgerV1.Ticket ticket){ledger.finish_handler(ticket);}
    synchronized ActorPooledIoV1 launch(PoolToken token,ActorRetirementLedgerV1.Ticket handler){
        if(closed)throw new IllegalStateException("registry closed");
        var pool=pools.get(token);
        if(pool==null)throw new IllegalStateException("foreign pool");
        return new ActorPooledIoV1(pool,ledger,handler,this);
    }
    // Trusted host observation only: settle after physical join or proven non-start.
    synchronized PhysicalTicket enroll_physical(){
        if(closed||physical_failed||physical.size()==physical_capacity)return null;
        var ticket=new PhysicalTicket();physical.put(ticket,Phase.LIVE);return ticket;
    }
    synchronized boolean cancel_physical(PhysicalTicket ticket){
        if(physical_failed||physical.get(ticket)!=Phase.LIVE)return false;
        physical.put(ticket,Phase.CANCELLED);return true;
    }
    synchronized boolean settle_physical(PhysicalTicket ticket){
        var phase=physical.get(ticket);
        if(physical_failed||(phase!=Phase.LIVE&&phase!=Phase.CANCELLED))return false;
        physical.remove(ticket);return true;
    }
    synchronized boolean quarantine_physical(PhysicalTicket ticket){
        var phase=physical.get(ticket);
        if(phase!=Phase.LIVE&&phase!=Phase.CANCELLED)return false;
        physical.put(ticket,Phase.QUARANTINE);physical_failed=true;return true;
    }
    record PhysicalSnapshot(int capacity,int available,int live,int cancelled,int quarantine,boolean failed){}
    synchronized PhysicalSnapshot physical_snapshot(){
        int l=0,c=0,q=0;
        for(var phase:physical.values())switch(phase){
            case LIVE -> l++;
            case CANCELLED -> c++;
            case QUARANTINE -> q++;
        }
        return new PhysicalSnapshot(physical_capacity,physical_capacity-physical.size(),l,c,q,physical_failed);
    }
    synchronized boolean close(){
        if(closed)return false;
        closed=true;ledger.close();
        for(var pool:pools.values())pool.close();
        return true;
    }
    synchronized boolean try_retire(){
        if(!closed)return false;
        if(retired)return true;
        boolean clean=true;
        for(var pool:pools.values())if(!pool.release_storage())clean=false;
        if(!clean||physical_failed||!physical.isEmpty()||!ledger.try_retire())return false;
        retired=true;return true;
    }
    // Diagnostic only: worker settlement can occur between individual observations.
    record Snapshot(boolean closed,boolean retired,long reserved_bytes,
        List<ActorPooledIoV1.Pool.Snapshot> pools,ActorRetirementLedgerV1.Stats ledger,long io_bytes){}
    synchronized Snapshot snapshot(){
        return new Snapshot(closed,retired,reserved,pools.values().stream().map(ActorPooledIoV1.Pool::snapshot).toList(),ledger.stats(),ledger.io_budget().used());
    }
}
