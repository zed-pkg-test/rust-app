package dev.oreslang.runtime;

import java.nio.ByteBuffer;
import java.nio.channels.Pipe;
import java.util.List;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.FutureTask;
import java.util.concurrent.TimeUnit;

public final class PoolPhysicalTailV1Smoke {
    static void need(boolean b){if(!b)throw new AssertionError("physical tail");}
    static void await(CountDownLatch l)throws InterruptedException{need(l.await(5,TimeUnit.SECONDS));}
    static void join(Thread t)throws InterruptedException{t.join(5000);need(!t.isAlive());}
    public static void main(String[] args)throws Exception{
        int cases=0,reads=0,joins=0;
        for(int round=0;round<64;round++){
            var r=new PoolRetirementRegistryV1(2,16,4,16,2);
            var peer=new PoolRetirementRegistryV1(1,8,2,8,1);
            var t=List.of(r.enroll_physical(),r.enroll_physical());
            var foreign=peer.enroll_physical();
            need(r.enroll_physical()==null&&!r.settle_physical(foreign));
            var h=r.begin_handler();
            var p=List.of(r.register(1,8),r.register(1,8));
            var work=List.of(r.launch(p.get(0),h),r.launch(p.get(1),h));
            var ready=new CountDownLatch(2);
            var release=List.of(new CountDownLatch(1),new CountDownLatch(1));
            var pipes=List.of(Pipe.open(),Pipe.open());
            var tasks=new java.util.ArrayList<FutureTask<Void>>();
            var threads=new java.util.ArrayList<Thread>();
            try{
                for(int i=0;i<2;i++){
                    final int index=i;
                    var task=new FutureTask<Void>(()->{
                        try(var source=pipes.get(index).source()){
                            var w=work.get(index);
                            w.run(b->{b.limit(1);while(b.hasRemaining())if(source.read(b)<0)throw new java.io.EOFException();});
                            need(w.settle((b,e)->need(e==null&&b.get(0)==41+index))==null);
                            ready.countDown();await(release.get(index));
                        }
                        return null;
                    });
                    tasks.add(task);var thread=new Thread(task);thread.setDaemon(true);threads.add(thread);thread.start();
                }
                r.finish_handler(h);r.close();peer.close();
                need(r.cancel_physical(t.get(0))&&!r.cancel_physical(t.get(0))&&r.enroll_physical()==null);
                for(int i=0;i<2;i++){var b=ByteBuffer.wrap(new byte[]{(byte)(41+i)});while(b.hasRemaining())pipes.get(i).sink().write(b);}
                await(ready);reads+=2;need(!r.try_retire());
                need(r.snapshot().io_bytes()==0&&r.snapshot().pools().stream().allMatch(x->x.storage_bytes()==0));
                need(r.physical_snapshot().live()==1&&r.physical_snapshot().cancelled()==1);
                for(int step=0;step<2;step++){
                    int i=(round+step)%2;release.get(i).countDown();join(threads.get(i));tasks.get(i).get(5,TimeUnit.SECONDS);joins++;
                    need(r.settle_physical(t.get(i))&&!r.settle_physical(t.get(i)));
                    need(r.try_retire()==(step==1)&&!peer.try_retire());
                }
                need(peer.settle_physical(foreign)&&peer.try_retire());cases++;
            }finally{for(var l:release)l.countDown();for(var pipe:pipes){pipe.sink().close();pipe.source().close();}for(var thread:threads)join(thread);}
        }
        int races=0;
        for(int i=0;i<128;i++){
            var r=new PoolRetirementRegistryV1(1,8,2,8,1);var gate=new CountDownLatch(1);
            var task=new FutureTask<PoolRetirementRegistryV1.PhysicalTicket>(()->{await(gate);return r.enroll_physical();});
            var thread=new Thread(task);thread.start();gate.countDown();r.close();boolean early=r.try_retire();
            join(thread);var t=task.get();need(early==(t==null));if(t!=null)need(r.settle_physical(t));
            need(r.try_retire()&&r.enroll_physical()==null);races++;
        }
        var r=new PoolRetirementRegistryV1(1,8,2,8,2);var stale=r.enroll_physical();need(r.settle_physical(stale));
        var a=r.enroll_physical();var b=r.enroll_physical();
        need(!r.settle_physical(stale)&&r.quarantine_physical(a)&&!r.settle_physical(a)&&!r.settle_physical(b));
        r.close();need(!r.try_retire()&&r.physical_snapshot().failed());
        need(cases==64&&reads==128&&joins==128&&races==128);
        System.out.println("JAVA_PHYSICAL_TAIL_PASS cases=64 reads=128 joins=128 seal_races=128");
    }
}
