using System;
using System.Threading;
using System.Threading.Tasks;
using Ores.Net.Runtime;

internal static class Program
{
    private static void Check(bool ok){if(!ok)throw new Exception("pump regression");}
    private static void Unexpected(ulong _) => throw new Exception("unexpected callback");
    private static void Main()
    {
        var p=new OwnerCompletionPump(1,3);
        var other=new OwnerCompletionPump(1);
        Check(p.CanDispatchHere());
        Check(p.TryReserve(out var a));Check(!p.TryReserve(out _));
        // Matching live slot and generation on two separate pumps.
        Check(other.TryReserve(out var foreignTicket));
        Check(!other.Complete(a,1)&&!other.Cancel(a)&&!p.Complete(default,1));
        Check(!p.Complete(foreignTicket,1)&&!p.Cancel(foreignTicket));
        Check(other.Complete(foreignTicket,19));
        Check(other.RunOne(0,v=>Check(v==19))==OwnerCompletionPump.Outcome.Ran);
        Check(p.Cancel(a));Check(p.TryReserve(out var b));
        Check(!p.Complete(a,2)&&!p.Cancel(a));
        Check(p.Complete(b,42)&&!p.Complete(b,43)&&!p.Cancel(b));
        var foreign=Task.Run(()=>{Check(!p.CanDispatchHere());Check(p.RunOne(0,Unexpected)==OwnerCompletionPump.Outcome.Foreign);});
        foreign.GetAwaiter().GetResult();
        Check(p.RunOne(0,v=>{
            Check(v==42&&!p.TryReserve(out _)&&!p.CanDispatchHere());
            Check(p.RunOne(0,Unexpected)==OwnerCompletionPump.Outcome.Busy);
        })==OwnerCompletionPump.Outcome.Ran);
        Check(p.CanDispatchHere());Check(p.TryReserve(out var terminal));Check(p.Cancel(terminal));Check(!p.TryReserve(out _));p.Seal();Check(p.RunOne(0,Unexpected)==OwnerCompletionPump.Outcome.Drained);
        // Use a separate pump for late completion and unwind controls.
        var q=new OwnerCompletionPump(1,1);
        Check(q.TryReserve(out var c));q.Seal();
        Check(!q.TryReserve(out _)&&q.RunOne(0,Unexpected)==OwnerCompletionPump.Outcome.Timeout);
        Check(q.Complete(c,9));
        try{q.RunOne(0,v=>{Check(v==9);throw new InvalidOperationException("callback");});throw new Exception("missing exception");}
        catch(InvalidOperationException e){Check(e.Message=="callback");}
        Check(q.CanDispatchHere()&&q.RunOne(0,Unexpected)==OwnerCompletionPump.Outcome.Drained);
        Check(!q.Complete(c,3));
        var exhausted=new OwnerCompletionPump(2,2);
        for(int pass=0;pass<2;pass++){
            Check(exhausted.TryReserve(out var x));Check(exhausted.TryReserve(out var y));
            Check(!exhausted.TryReserve(out _));Check(exhausted.Cancel(x));Check(exhausted.Complete(y,7));
            Check(exhausted.RunOne(0,v=>Check(v==7))==OwnerCompletionPump.Outcome.Ran);
        }
        Check(!exhausted.TryReserve(out _));exhausted.Seal();
        Check(exhausted.RunOne(0,Unexpected)==OwnerCompletionPump.Outcome.Drained);
        for(int i=0;i<256;i++){
            var r=new OwnerCompletionPump(1);Check(r.TryReserve(out var ticket));
            var x=Task.Run(()=>r.Complete(ticket,11));var y=Task.Run(()=>r.Cancel(ticket));
            Task.WaitAll(x,y);Check(x.Result!=y.Result);r.Seal();
            var result=r.RunOne(0,v=>Check(v==11));
            Check(result==OwnerCompletionPump.Outcome.Ran||result==OwnerCompletionPump.Outcome.Drained);
            Check(r.RunOne(0,Unexpected)==OwnerCompletionPump.Outcome.Drained);
        }
        var pump=new OwnerCompletionPump(8);var producers=new Task[4];
        for(int i=0;i<4;i++){
            int id=i;
            producers[i]=Task.Run(()=>{
                for(ulong n=1;n<=5000;n++){
                    OwnerCompletionPump.Ticket ticket;
                    while(!pump.TryReserve(out ticket)){Thread.Yield();}
                    Check(pump.Complete(ticket,((ulong)id<<32)|n));
                }
            });
        }
        var seen=new ulong[4];
        for(int n=0;n<20000;n++){
            Check(pump.RunOne(5000,v=>{
                int id=(int)(v>>32);Check(id>=0&&id<4);
                Check((v&0xffffffffUL)==++seen[id]);
            })==OwnerCompletionPump.Outcome.Ran);
        }
        Task.WaitAll(producers);foreach(ulong n in seen)Check(n==5000);
        pump.Seal();Check(pump.RunOne(0,Unexpected)==OwnerCompletionPump.Outcome.Drained);
        Check(!pump.TryReserve(out _));
        foreach(int capacity in new int[]{1,2,3,8,17,64,65536})
        {
            var balanced=new OwnerCompletionPump(capacity,3);
            for(ulong generation=1;generation<=3;generation++)
                for(int slot=0;slot<capacity;slot++)
                {
                    Check(balanced.TryReserve(out var ticket));
                    Check(ticket.Slot==slot&&ticket.Generation==generation);
                    Check(balanced.Cancel(ticket));
                }
            Check(!balanced.TryReserve(out _));balanced.Seal();
            Check(balanced.RunOne(0,Unexpected)==OwnerCompletionPump.Outcome.Drained);
        }
        Console.WriteLine("NET_OWNER_PUMP_PASS records=20000 races=256 exhaustion=4 balanced=196893");
    }
}
