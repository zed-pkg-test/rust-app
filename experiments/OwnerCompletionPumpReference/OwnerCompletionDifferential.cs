internal static class OwnerCompletionDifferential
{
    private sealed class Slot(int stamp, ulong seed)
    {
        public int Phase, Id = -1, Stamp = stamp;
        public ulong Generation = seed, Value;
    }
    private sealed class Rng(uint x)
    {
        private uint state = x;
        public uint Next() { state ^= state << 13; state ^= state >> 17; state ^= state << 5; return state; }
        public int Mod(int n) => (int)(Next() % (uint)n);
        public ulong Value() => ((ulong)Next() << 32) | Next();
    }
    private static void Check(bool ok) { if (!ok) throw new InvalidOperationException("differential"); }
    private static void No(ulong _) => throw new InvalidOperationException("unexpected callback");
    public static void Run()
    {
        int decisions = 0;
        ulong digest=14695981039346656037UL;
        void Mix(ulong value){for(int i=0;i<8;i++)digest=unchecked((digest^((value>>(8*i))&255UL))*1099511628211UL);}
        foreach (int cap in new[]{1,2,4,8})
        foreach (ulong seed in new[]{0UL,(1UL<<63)-2,ulong.MaxValue-3,ulong.MaxValue})
        for (int trial=0;trial<8;trial++)
        {
            var p=new OwnerCompletionPump(cap,seed); Check(p.CanDispatchHere());
            Check(!Task.Run(p.CanDispatchHere).Result);
            var slots=Enumerable.Range(0,cap).Select(i=>new Slot(cap-i,seed)).ToArray();
            var ready=new Queue<int>();
            var tickets=new List<OwnerCompletionPump.Ticket?>();
            var rng=new Rng(0x9e3779b9u^(uint)cap^unchecked((uint)trial*0x45d9f3bu));
            int stamp=cap;bool sealedPump=false;
            for(int step=0;step<512;step++)
            {
                if(step==480){p.Seal();sealedPump=true;}
                int op=rng.Mod(7),id=tickets.Count==0?0:rng.Mod(tickets.Count);ulong value=rng.Value();
                Mix((ulong)op);Mix((ulong)id);Mix(value);
                if(op<2)
                {
                    Slot? chosen=null;
                    if(!sealedPump)foreach(var s in slots)if(s.Phase==0&&s.Generation!=ulong.MaxValue&&(chosen is null||s.Stamp>chosen.Stamp))chosen=s;
                    var actual=p.Reserve();Check((actual is not null)==(chosen is not null));Mix(actual is not null?1UL:0UL);
                    if(chosen is not null){chosen.Phase=1;chosen.Generation++;chosen.Id=tickets.Count;}
                    tickets.Add(actual);
                }
                else if(op==2||op==3)
                {
                    int chosen=Array.FindIndex(slots,s=>s.Phase==1&&s.Id==id);
                    var t=id<tickets.Count?tickets[id]:null;
                    bool actual=op==2?p.Complete(t,value):p.Cancel(t);Check(actual==(chosen>=0));Mix(actual?1UL:0UL);
                    if(chosen>=0){var s=slots[chosen];if(op==2){s.Phase=2;s.Value=value;ready.Enqueue(chosen);}else{s.Phase=0;s.Stamp=++stamp;}}
                }
                else
                {
                    bool has=ready.TryDequeue(out int i);
                    var expected=has?OwnerCompletionPump.Outcome.Ran:sealedPump&&slots.All(s=>s.Phase==0)?OwnerCompletionPump.Outcome.Drained:OwnerCompletionPump.Outcome.Timeout;
                    ulong delivered=0;int callbacks=0;
                    var actual=p.RunOne(0,v=>{delivered=v;callbacks++;Check(has&&slots[i].Value==v);Check(!p.CanDispatchHere());Check(p.RunOne(0,No)==OwnerCompletionPump.Outcome.Busy);});
                    Check(actual==expected&&callbacks==(has?1:0));Mix(actual==OwnerCompletionPump.Outcome.Ran?1UL:actual==OwnerCompletionPump.Outcome.Drained?2UL:0UL);Mix(delivered);
                    if(has){slots[i].Phase=0;slots[i].Stamp=++stamp;}Check(p.CanDispatchHere());
                }
                decisions++;
            }
            p.Seal();
            for(int id=0;id<tickets.Count;id++){
                var chosen=Array.Find(slots,s=>s.Phase==1&&s.Id==id);
                Check(p.Cancel(tickets[id])==(chosen is not null));if(chosen is not null)chosen.Phase=0;
            }
            while(ready.TryDequeue(out int i)){var s=slots[i];Check(p.RunOne(0,v=>Check(v==s.Value))==OwnerCompletionPump.Outcome.Ran);s.Phase=0;}
            Check(p.RunOne(0,No)==OwnerCompletionPump.Outcome.Drained);Check(p.CanDispatchHere());
        }
        var pump=new OwnerCompletionPump(1);Check(pump.Complete(pump.Reserve(),1));
        try{pump.RunOne(0,_=>{Check(!pump.CanDispatchHere());throw new ApplicationException("callback");});throw new InvalidOperationException();}
        catch(ApplicationException e){Check(e.Message=="callback");}
        Check(pump.CanDispatchHere());Check(decisions==65536);
        Check(digest==0x58e4eb32c7fc0937UL);
        Console.WriteLine("DOTNET_OWNER_DIFFERENTIAL_PASS decisions=65536 scenarios=128");
        Console.WriteLine($"ATTO_OWNER_TRACE_V1_PASS decisions=65536 digest={digest:x16}");
    }
}
