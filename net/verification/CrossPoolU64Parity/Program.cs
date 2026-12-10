using L = Ores.Net.Runtime.MultiPoolReservationLedgerV1;

static class CrossPoolU64Parity {
    static void Need(bool ok) { if (!ok) throw new InvalidOperationException("cross-pool parity"); }
    static void Usage(L ledger, ulong[] expected) {
        var actual = new ulong[3]; Need(ledger.SnapshotInto(actual) && actual.SequenceEqual(expected));
    }
    static void Main() {
        ulong[] vals = { 0, 1, ulong.MaxValue-1, ulong.MaxValue };
        var zeros = new ulong[3];
        for (int variant=0; variant<4; variant++) {
            int cases=0, accepted=0, denied=0, zero=0;
            foreach (ulong a in vals) foreach (ulong b in vals) foreach (ulong c in vals) {
                ulong[] cap = { a,b,c };
                for (int mask=0;mask<8;mask++) {
                    var peer=new ulong[3];
                    for (int i=0;i<3;i++) if ((mask&(1<<i))!=0) peer[i]=cap[i];
                    for (int code=0;code<125;code++) {
                        var l=new L(cap,2);
                        var peerReq=peer.Select(x=>(ulong?)x).ToArray();
                        L.Receipt? p=null; L.ValueReceipt pv=default;
                        if ((variant&1)==0) { p=l.Reserve(peerReq); Need(p is not null); }
                        else Need(l.TryReserveValue(peerReq,out pv));
                        var req=new ulong?[3]; var expect=(ulong[])peer.Clone();
                        int x=code; bool selected=false,fit=true;
                        for (int i=0;i<3;i++,x/=5) {
                            int digit=x%5; if(digit==0)continue;
                            selected=true; req[i]=vals[digit-1];
                            UInt128 sum=(UInt128)peer[i]+vals[digit-1];
                            if(sum>cap[i])fit=false;else expect[i]=(ulong)sum;
                        }
                        L.Receipt? r=null; L.ValueReceipt rv=default;
                        bool ok;
                        if ((variant&2)==0) { r=l.Reserve(req); ok=r is not null; }
                        else ok=l.TryReserveValue(req,out rv);
                        Need(ok==(selected&&fit));
                        if(ok) {
                            accepted++; if(expect.SequenceEqual(peer))zero++;
                            Usage(l,expect);
                            Need(l.Reserve(new ulong?[]{0,0,0}) is null);
                            Need(!l.TryReserveValue(new ulong?[]{0,0,0},out _));
                            Usage(l,expect);
                            if((variant&2)==0) { Need(l.AcknowledgeReclaim(r)); Need(!l.AcknowledgeReclaim(r)); }
                            else { Need(l.AcknowledgeReclaimValue(rv)); Need(!l.AcknowledgeReclaimValue(rv)); }
                        } else { denied++; Usage(l,peer); }
                        Usage(l,peer);
                        if((variant&1)==0) Need(l.AcknowledgeReclaim(p));
                        else Need(l.AcknowledgeReclaimValue(pv));
                        Usage(l,zeros); cases++;
                    }
                }
            }
            Need(cases==64000&&accepted==10136&&denied==53864&&zero==3584);
            Console.WriteLine($"NET_CROSS_POOL_PASS variant={variant} cases={cases} accepted={accepted} denied={denied} zero_admissions={zero}");
        }
    }
}
