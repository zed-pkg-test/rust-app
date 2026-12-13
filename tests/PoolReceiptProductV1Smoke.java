package dev.oreslang.runtime;

import java.util.ArrayList;
import java.util.List;

public final class PoolReceiptProductV1Smoke {
    private static void check(boolean ok){if(!ok)throw new AssertionError("receipt product");}
    private static void permutations(int[] order,int at,List<int[]> result){
        if(at==order.length){result.add(order.clone());return;}
        for(int i=at;i<order.length;i++){
            int tmp=order[at];order[at]=order[i];order[i]=tmp;
            permutations(order,at+1,result);
            tmp=order[at];order[at]=order[i];order[i]=tmp;
        }
    }
    public static void main(String[] args)throws Exception{
        var orders=new ArrayList<int[]>();permutations(new int[]{0,1,2,3,4,5},0,orders);
        int histories=0,leases=0,receipts=0,quarantine=0;
        for(var order:orders)for(int mask=0;mask<16;mask++){
            var r=new PoolRetirementRegistryV1(2,32,5,32,2);
            var peer=new PoolRetirementRegistryV1(1,8,1,8,1);
            var a=r.register(3,8);var b=r.register(1,8);var h=r.begin_handler();
            var old=r.enroll_physical();check(old!=null&&r.settle_physical(old));
            var tickets=List.of(r.enroll_physical(),r.enroll_physical());var foreign=peer.enroll_physical();
            check(r.enroll_physical()==null&&!r.settle_physical(old)&&!r.settle_physical(foreign));
            var work=new ArrayList<ActorPooledIoV1>();
            for(int i=0;i<4;i++){final int id=i;var w=r.launch(i<3?a:b,h);w.run(v->v.put(0,(byte)(id+1)));work.add(w);}
            check(r.close());r.finish_handler(h);peer.close();
            int cancelled=mask%2;check(r.cancel_physical(tickets.get(cancelled))&&!r.cancel_physical(tickets.get(cancelled)));
            check(r.enroll_physical()==null);
            int live=4,driver=2,cancelDebt=1;int[] left={3,1};
            for(int event:order){
                check(!r.try_retire());var s=r.snapshot();var t=r.physical_snapshot();
                check(!s.retired()&&!s.ledger().retired()&&s.io_bytes()==8L*live&&s.ledger().handlers()==0);
                check(t.live()+t.cancelled()==driver&&t.cancelled()==cancelDebt);
                for(int j=0;j<2;j++)check(s.pools().get(j).leased()==left[j]&&s.pools().get(j).storage_bytes()==(left[j]==0?0:j==0?24:8));
                if(event<4){
                    boolean fail=(mask&(1<<event))!=0;var fault=new Exception("callback fault");
                    check(work.get(event).settle((v,e)->{
                        check(e==null&&v.get(0)==event+1&&!r.try_retire());
                        if(fail)throw fault;
                    })==(fail?fault:null));
                    live--;left[event<3?0:1]--;leases++;
                }else{
                    int i=event-4;
                    // Trusted abstract return; actual pipe joins are tested separately.
                    check(r.settle_physical(tickets.get(i))&&!r.settle_physical(tickets.get(i)));
                    driver--;if(i==cancelled)cancelDebt--;receipts++;
                }
                check(r.try_retire()==(live==0&&driver==0));check(!peer.try_retire());
            }
            check(r.snapshot().retired()&&peer.settle_physical(foreign)&&peer.try_retire());histories++;
        }
        for(int i=0;i<64;i++){
            var r=new PoolRetirementRegistryV1(1,16,3,16,2);
            var p=r.register(2,8);var h=r.begin_handler();var a=r.enroll_physical();var b=r.enroll_physical();
            var work=List.of(r.launch(p,h),r.launch(p,h));r.close();r.finish_handler(h);
            if((i&1)!=0)check(r.cancel_physical(a));
            check(r.quarantine_physical(a)&&!r.settle_physical(a)&&!r.settle_physical(b));
            for(var w:work){w.run(v->v.put(0,(byte)7));check(w.settle((v,e)->check(e==null&&v.get(0)==7))==null);}
            check(!r.try_retire());var s=r.snapshot();var t=r.physical_snapshot();
            check(s.pools().get(0).storage_bytes()==0&&s.io_bytes()==0&&!s.retired()&&t.failed()&&t.quarantine()==1&&t.live()==1);quarantine++;
        }
        // Fatal callback Error is not a recoverable Exception; retain its debt.
        for(int i=0;i<2;i++){
            var r=new PoolRetirementRegistryV1(1,8,2,8,1);var p=r.register(1,8);var h=r.begin_handler();
            var t=r.enroll_physical();var w=r.launch(p,h);w.run(v->v.put(0,(byte)9));r.close();r.finish_handler(h);
            var fault=new AssertionError("fatal callback");
            try{w.settle((v,e)->{throw fault;});throw new AssertionError("missing fatal error");}
            catch(AssertionError e){check(e==fault);}
            if(i==0)check(r.cancel_physical(t));
            check(r.settle_physical(t)&&!r.try_retire()&&r.snapshot().io_bytes()==8&&r.snapshot().pools().get(0).leased()==1);
        }
        check(histories==11520&&leases==46080&&receipts==23040&&quarantine==64);
        System.out.println("JAVA_RECEIPT_PRODUCT_PASS histories=11520 leases=46080 receipts=23040 quarantine=64 fatal_callback=2");
        PoolPhysicalTailV1Smoke.main(args);
    }
}
