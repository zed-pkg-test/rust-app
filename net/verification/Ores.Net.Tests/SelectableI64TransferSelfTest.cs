using Ores.Net.Runtime;
using C = Ores.Net.Runtime.SelectableI64Channel;
using S = Ores.Net.Runtime.SelectableI64Channel.TransferStatus;

internal static class SelectableI64TransferSelfTest
{
    private static void Check(bool condition, string reason)
    {
        if (!condition) throw new InvalidOperationException("transfer: " + reason);
    }
    private static void Miss(C a, C b, S expected)
    {
        int ac = a.Count, bc = b.Count;
        Check(C.TryTransferDeferred(a, b, out var receipt) == expected && receipt is null, "miss status");
        Check(a.Count == ac && b.Count == bc, "miss mutated rings");
    }
    private static void Move(C a, C b)
    {
        Check(C.TryTransferDeferred(a, b, out var p) == S.Transferred && p is not null, "commit");
        Check(p!.Publish(), "first publication");
        Check(!p.Publish(), "duplicate publication");
    }
    private static void ClosureAndFifo()
    {
        var a = new C(2, 3); var b = new C(1, 4);
        Miss(a, b, S.SourceEmpty);
        Check(a.TryWrite(11) && a.TryWrite(42), "seed");
        Move(a,b); Miss(a,b,S.DestinationFull);
        Check(b.TryRead(out var v) && v == 11, "FIFO first");
        Check(a.Close(), "close source");
        Move(a,b); Check(b.TryRead(out v) && v == 42 && !b.Closed, "drain prefix");
        b.Close(); Miss(a,b,S.SourceEof);
        var c = new C(1); Check(c.TryWrite(7), "seed closed sink case");
        Miss(c,b,S.DestinationClosed); Check(c.TryRead(out v) && v == 7, "sink failure preserves source");
        try { C.TryTransferDeferred(c,c,out _); throw new Exception("alias accepted"); }
        catch (ArgumentException) { }
    }
    private static void DeferredPublication()
    {
        var a = new C(1); var b = new C(2);
        Check(a.TryWrite(42), "seed");
        C.TransferPublication? receipt = null;
        int writes = 0, reads = 0; bool sawCommitted = false, reentrantRejected = false, locksFree = false;
        var writer = a.SubscribeWritable(subscription => {
            writes++;
            sawCommitted = a.Count == 0 && b.Count == 1;
            reentrantRejected = !receipt!.Publish();
            var worker = new Thread(() => { _ = a.Count; _ = b.Count; }) { IsBackground = true };
            worker.Start(); locksFree = worker.Join(TimeSpan.FromSeconds(3));
        });
        var reader = b.SubscribeReadable(_ => { reads++; throw new InvalidOperationException("observer"); });
        try {
            Check(C.TryTransferDeferred(a,b,out receipt) == S.Transferred && receipt is not null, "deferred commit");
            Check(writes == 0 && reads == 0 && a.Count == 0 && b.Count == 1, "deferred callbacks");
            var publication = receipt!;
            int winners = 0;
            Parallel.Invoke(() => { if (publication.Publish()) Interlocked.Increment(ref winners); },
                            () => { if (publication.Publish()) Interlocked.Increment(ref winners); });
            Check(winners == 1 && writes == 1 && reads == 1, "exactly once publication");
            Check(sawCommitted && reentrantRejected && locksFree, "publication boundary");
            Check(b.NotificationFailure?.Message == "observer" && a.NotificationFailure is null, "observer failure accounting");
            Check(b.TryRead(out var v) && v == 42, "callback failure did not roll back");
        } finally { writer.Close(); reader.Close(); }
    }
    private static void OpposingTransfers()
    {
        const int rounds = 100, attempts = 1000;
        for (int round = 0; round < rounds; round++)
        {
            var a = new C(2, 3); var b = new C(3, 4);
            Check(a.TryWrite(1) && a.TryWrite(2) && b.TryWrite(3), "seed opposing");
            Exception? e1 = null, e2 = null;
            using var barrier = new Barrier(2);
            void Run(C src, C dst)
            {
                Check(barrier.SignalAndWait(TimeSpan.FromSeconds(5)), "start");
                for (int i = 0; i < attempts; i++) {
                    var status = C.TryTransferDeferred(src, dst, out var p);
                    if (status == S.Transferred) Check(p is not null && p.Publish(), "publish");
                    else Check(p is null && (status == S.SourceEmpty || status == S.DestinationFull), "live miss");
                }
            }
            var x = new Thread(() => { try { Run(a,b); } catch(Exception e) { e1=e; } }) { IsBackground=true };
            var y = new Thread(() => { try { Run(b,a); } catch(Exception e) { e2=e; } }) { IsBackground=true };
            x.Start(); y.Start();
            Check(x.Join(TimeSpan.FromSeconds(10)) && y.Join(TimeSpan.FromSeconds(10)), "deadlock");
            if (e1 is not null || e2 is not null) throw new Exception("worker failed", e1 ?? e2);
            var all = new List<long>();
            while (a.TryRead(out var v)) all.Add(v);
            while (b.TryRead(out var w)) all.Add(w);
            all.Sort(); Check(all.SequenceEqual(new long[]{1,2,3}), "lost or duplicated value");
        }
        Console.WriteLine("NET_TRANSFER_PASS histories=100 opposing_attempts=200000");
    }
    public static void Run() { ClosureAndFifo(); DeferredPublication(); OpposingTransfers(); }
}
