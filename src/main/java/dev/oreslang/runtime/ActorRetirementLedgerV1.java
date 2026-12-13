package dev.oreslang.runtime;

import java.util.IdentityHashMap;
import java.nio.ByteBuffer;
import java.util.function.IntFunction;

/** Trusted host obligation ledger. Not a scheduler or an OS I/O fence. */
final class ActorRetirementLedgerV1 {
    static final class Ticket { private Ticket() {} }
    private enum Stage { HANDLER, ALLOCATING, IO, IO_CANCEL_REQUESTED, CALLBACK }
    record Stats(int handlers, int io, int callbacks, boolean closing, boolean retired) {}
    record IoBudget(long capacity, long used, long free) {}
    private static final class Entry {
        Stage stage; final long bytes;
        Entry(Stage stage, long bytes) { this.stage=stage; this.bytes=bytes; }
    }
    // Stable identity without retaining the ledger through a pooled association.
    private final Object pool_identity = new Object();
    Object pool_identity(){return pool_identity;}
    private final int limit;
    private final long byte_limit;
    private long used_bytes;
    private final IdentityHashMap<Ticket, Entry> live = new IdentityHashMap<>();
    private boolean closing, retired;

    ActorRetirementLedgerV1(int limit) { this(limit, Long.MAX_VALUE); }
    ActorRetirementLedgerV1(int limit, long byte_limit) {
        if (limit < 1 || limit > 4096) throw new IllegalArgumentException("bounds");
        if (byte_limit < 0) throw new IllegalArgumentException("byte bounds");
        this.limit = limit; this.byte_limit=byte_limit;
    }
    private Ticket add(Stage stage, long bytes) {
        if (retired) throw new IllegalStateException("retired");
        if (live.size() == limit) throw new IllegalStateException("full");
        var token = new Ticket(); live.put(token, new Entry(stage, bytes)); used_bytes+=bytes; return token;
    }
    private Entry require(Ticket token, Stage stage) {
        var entry=live.get(token);
        if (entry==null || entry.stage!=stage) throw new IllegalStateException("obligation");
        return entry;
    }
    // Scheduler integration must hold its dispatch/retirement exclusion too.
    synchronized Ticket begin_handler() {
        if (closing) throw new IllegalStateException("closing");
        return add(Stage.HANDLER,0);
    }
    synchronized void check_io_admission(Ticket handler, long bytes) {
        require(handler, Stage.HANDLER);
        if (bytes<0) throw new IllegalArgumentException("byte bounds");
        if (live.size()==limit) throw new IllegalStateException("full");
        if (bytes>byte_limit-used_bytes) throw new IllegalStateException("byte full");
    }
    synchronized Ticket launch_io(Ticket handler) { return launch_io(handler,0); }
    synchronized Ticket launch_io(Ticket handler,long bytes) { check_io_admission(handler,bytes); return add(Stage.IO,bytes); }
    record Admission(Ticket ticket, ByteBuffer buffer) {}
    Admission allocate_io(Ticket handler,int bytes) { return allocate_io(handler,bytes,ByteBuffer::allocate); }
    // Trusted allocator seam. Allocation runs outside the monitor; the
    // unpublished reservation remains charged until commit or rollback.
    Admission allocate_io(Ticket handler,int bytes,IntFunction<ByteBuffer> allocator) {
        final Ticket ticket;
        synchronized (this) {
            check_io_admission(handler,bytes);
            ticket=add(Stage.ALLOCATING,bytes);
        }
        final Admission admitted;
        try {
            var buffer=allocator.apply(bytes);
            if (buffer==null || buffer.capacity()!=bytes) throw new IllegalArgumentException("allocation extent");
            admitted=new Admission(ticket,buffer);
        } catch (RuntimeException | Error failure) {
            synchronized (this) {
                var entry=require(ticket,Stage.ALLOCATING);
                live.remove(ticket); used_bytes-=entry.bytes;
            }
            throw failure;
        }
        synchronized (this) { require(ticket,Stage.ALLOCATING).stage=Stage.IO; }
        return admitted;
    }
    // Coherent diagnostic view, not retirement authority. Live handlers
    // may launch descendants after close, so positive debt is not monotone.
    record RetirementDebt(int capacity,int free,int handlers,int allocating,int io,
        int cancel_requested,int callbacks,long used_bytes,boolean closing,boolean retired) {
        boolean can_retire(){return closing&&free==capacity&&used_bytes==0;}
    }
    synchronized RetirementDebt retirement_debt(){
        int h=0,a=0,i=0,c=0,q=0;
        for(var entry:live.values())switch(entry.stage){
            case HANDLER -> h++;
            case ALLOCATING -> a++;
            case IO -> i++;
            case IO_CANCEL_REQUESTED -> c++;
            case CALLBACK -> q++;
        }
        return new RetirementDebt(limit,limit-live.size(),h,a,i,c,q,used_bytes,closing,retired);
    }
    synchronized IoBudget io_budget() { return new IoBudget(byte_limit,used_bytes,byte_limit-used_bytes); }
    private Entry require_io(Ticket t) {
        var entry = live.get(t);
        if (entry==null || (entry.stage != Stage.IO && entry.stage != Stage.IO_CANCEL_REQUESTED)) throw new IllegalStateException("obligation");
        return entry;
    }
    // Intent only: retain the obligation until physical completion.
    synchronized boolean request_cancel(Ticket t) {
        var entry=require_io(t);
        if (entry.stage == Stage.IO_CANCEL_REQUESTED) return false;
        entry.stage=Stage.IO_CANCEL_REQUESTED; return true;
    }
    synchronized void complete_io(Ticket t) { require_io(t).stage=Stage.CALLBACK; }
    synchronized void start_callback(Ticket t) { require(t, Stage.CALLBACK).stage=Stage.HANDLER; }
    synchronized void finish_handler(Ticket t) { var entry=require(t, Stage.HANDLER); live.remove(t); used_bytes-=entry.bytes; }
    synchronized void close() { closing = true; }
    synchronized boolean try_retire() {
        if (!closing || !live.isEmpty() || used_bytes!=0) return false;
        retired = true; return true;
    }
    synchronized Stats stats() {
        int h = 0, i = 0, c = 0;
        for (var entry : live.values()) switch (entry.stage) {
            case HANDLER -> h++;
            case ALLOCATING, IO, IO_CANCEL_REQUESTED -> i++;
            case CALLBACK -> c++;
        }
        return new Stats(h, i, c, closing, retired);
    }
}
