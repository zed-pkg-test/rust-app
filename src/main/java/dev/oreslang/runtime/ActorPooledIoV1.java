package dev.oreslang.runtime;

import java.nio.ByteBuffer;
import java.util.Arrays;
import java.util.concurrent.atomic.AtomicReference;

/** Trusted host pool. Worker and callback must stop all buffer access on return;
 * retaining aliases is forbidden. Payload storage is fixed, not all JVM allocation. */
final class ActorPooledIoV1 {
    static final class Pool {
        private byte[][] storage;
        private final int extent;
        private final int[] free;
        private int available;
        private boolean closed;
        private Object associated_identity;
        private boolean mixed_association;
        // Record successful admissions only, before the leased slot can return.
        private synchronized void associate(ActorRetirementLedgerV1 ledger){
            if(mixed_association)return;
            Object identity=ledger.pool_identity();
            if(associated_identity==null)associated_identity=identity;
            else if(associated_identity!=identity){mixed_association=true;associated_identity=null;}
        }
        Pool(int slots,int extent){
            if(slots<1||slots>4096||extent<1)throw new IllegalArgumentException("pool bounds");
            this.extent=extent;storage=new byte[slots][extent];free=new int[slots];available=slots;
            for(int i=0;i<slots;i++)free[i]=slots-1-i;
        }
        // Reusable fixed storage, not heap deallocation or a joint ledger snapshot.
        record Snapshot(int capacity,int extent,int available,int leased,long storage_bytes,boolean closed){
            boolean drained(){return closed&&leased==0;}
        }
        synchronized Snapshot snapshot(){
            return new Snapshot(free.length,extent,available,free.length-available,
                storage==null?0:(long)free.length*extent,closed);
        }
        // Independent pool admission fence; not an actor-retirement receipt.
        synchronized void close(){closed=true;}
        record DrainStatus(int capacity,int available,int leased,boolean closed){
            boolean drained(){return closed&&leased==0;}
        }
        synchronized DrainStatus drain_status(){return new DrainStatus(free.length,available,free.length-available,closed);}
        // Close makes clean drainage stable. Drop owned references, not a GC receipt.
        synchronized boolean release_storage(){
            if(!closed||available!=free.length)return false;
            storage=null;return true;
        }
        // Pool release is irreversible; identity history is stable once released.
        // Other scheduler and alias fences remain the trusted caller's responsibility.
        boolean try_retire_after_storage_release(ActorRetirementLedgerV1 ledger){
            if(ledger==null)return false;
            synchronized(this){if(storage!=null||mixed_association||associated_identity!=ledger.pool_identity())return false;}
            return ledger.try_retire();
        }
        synchronized int available(){return available;}
        private synchronized int acquire(){
            if(closed)throw new IllegalStateException("pool closed");
            if(available==0)throw new IllegalStateException("pool full");
            return free[--available];
        }
        private void release(int slot){
            Arrays.fill(storage[slot],(byte)0);
            synchronized(this){free[available++]=slot;}
        }
    }
    @FunctionalInterface interface Operation {void run(ByteBuffer buffer)throws Exception;}
    @FunctionalInterface interface Callback {void run(ByteBuffer buffer,Exception error)throws Exception;}
    private enum Stage { READY,RUNNING,CALLBACK,SETTLING,SETTLED }
    private final Pool pool;
    private final ActorRetirementLedgerV1 ledger;
    private final ActorRetirementLedgerV1.Ticket ticket;
    private final int slot;
    private final Object settlement_gate;
    private final AtomicReference<Stage> stage=new AtomicReference<>(Stage.READY);
    private Exception error;
    ActorPooledIoV1(Pool pool,ActorRetirementLedgerV1 ledger,ActorRetirementLedgerV1.Ticket handler){
        this(pool,ledger,handler,null);
    }
    ActorPooledIoV1(Pool pool,ActorRetirementLedgerV1 ledger,ActorRetirementLedgerV1.Ticket handler,Object settlement_gate){
        this.settlement_gate=settlement_gate;
        this.pool=pool;this.ledger=ledger;slot=pool.acquire();
        try{ticket=ledger.launch_io(handler,pool.storage[slot].length);}
        catch(RuntimeException failure){pool.release(slot);throw failure;}
        pool.associate(ledger);
        // Fatal Errors fail closed; they must not create a false settlement.
    }
    boolean request_cancel(){return ledger.request_cancel(ticket);}
    void run(Operation operation){
        if(operation==null)throw new NullPointerException("operation");
        claim(Stage.READY,Stage.RUNNING);
        try{operation.run(ByteBuffer.wrap(pool.storage[slot]));}catch(Exception e){error=e;}
        ledger.complete_io(ticket);stage.set(Stage.CALLBACK);
    }
    void fail_submission(Exception error){
        if(error==null)throw new NullPointerException("submission error");
        run(buffer->{throw error;});
    }
    Exception settle(Callback callback){
        if(callback==null)throw new NullPointerException("callback");
        claim(Stage.CALLBACK,Stage.SETTLING);ledger.start_callback(ticket);
        Exception failure=null;
        try{callback.run(ByteBuffer.wrap(pool.storage[slot]),error);}catch(Exception e){failure=e;}
        if(settlement_gate==null)publish_settlement();
        else synchronized(settlement_gate){publish_settlement();}
        return failure;
    }
    private void publish_settlement(){
        pool.release(slot);error=null;ledger.finish_handler(ticket);stage.set(Stage.SETTLED);
    }
    private void claim(Stage from,Stage to){
        if(!stage.compareAndSet(from,to))throw new IllegalStateException("execution stage");
    }
}
