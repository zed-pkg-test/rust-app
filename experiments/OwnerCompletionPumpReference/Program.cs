using System.Diagnostics;

// Standalone managed host reference. Not production scheduler or zero-GC proof.
public sealed class OwnerCompletionPump
{
    // Typed value handle: no boxing at the reservation/settlement boundary.
    // Assembly is trusted; reflection/unsafe or malicious same-assembly code is out of scope.
    public readonly struct Ticket
    {
        internal readonly object? Identity;
        internal readonly int Slot;
        internal readonly ulong Generation;
        internal Ticket(object identity, int slot, ulong generation)
        { Identity = identity; Slot = slot; Generation = generation; }
    }
    public enum Outcome { Ran, Timeout, Drained, Foreign, Busy }
    private enum Phase : byte { Free, Reserved, Ready, Running }
    private readonly object gate = new(), identity = new();
    private readonly Thread owner = Thread.CurrentThread;
    private readonly Phase[] phases;
    private readonly ulong[] generations, values;
    private readonly int[] free, ready;
    private int freeCount, head, tail, queued, live;
    private bool sealedPump, active;

    public OwnerCompletionPump(int capacity) : this(capacity, 0) {}
    // Test-only seed; never resets an existing pump's identity or generation.
    internal OwnerCompletionPump(int capacity, ulong initialGeneration)
    {
        if (capacity < 1 || capacity > 65536) throw new ArgumentOutOfRangeException(nameof(capacity));
        phases = new Phase[capacity]; generations = new ulong[capacity]; values = new ulong[capacity];
        free = new int[capacity]; ready = new int[capacity];
        for (int i = 0; i < capacity; i++)
        {
            generations[i] = initialGeneration;
            if (initialGeneration != ulong.MaxValue) free[freeCount++] = capacity - 1 - i;
        }
    }
    private int Advance(int i) => i + 1 == phases.Length ? 0 : i + 1;
    private bool Valid(Ticket t) => ReferenceEquals(t.Identity, identity)
        && (uint)t.Slot < (uint)phases.Length && generations[t.Slot] == t.Generation;
    private void Release(int i)
    {
        phases[i] = Phase.Free; values[i] = 0; live--;
        if (generations[i] != ulong.MaxValue) free[freeCount++] = i;
    }
    public Ticket? Reserve()
    {
        lock (gate)
        {
            if (sealedPump || freeCount == 0) return null;
            int i = free[freeCount - 1];
            // Construct checked value before debiting the free stack.
            var ticket = new Ticket(identity, i, checked(generations[i] + 1));
            freeCount--; generations[i] = ticket.Generation; phases[i] = Phase.Reserved; live++;
            return ticket;
        }
    }
    public bool Complete(Ticket? handle, ulong value)
    {
        lock (gate)
        {
            if (handle is not Ticket t || !Valid(t) || phases[t.Slot] != Phase.Reserved) return false;
            values[t.Slot] = value; phases[t.Slot] = Phase.Ready;
            ready[tail] = t.Slot; tail = Advance(tail); queued++;
            Monitor.Pulse(gate); return true;
        }
    }
    public bool Cancel(Ticket? handle)
    {
        lock (gate)
        {
            if (handle is not Ticket t || !Valid(t) || phases[t.Slot] != Phase.Reserved) return false;
            Release(t.Slot); Monitor.Pulse(gate); return true;
        }
    }
    public void Seal() { lock (gate) { sealedPump = true; Monitor.Pulse(gate); } }
    // Owner-only advisory query, not an execution lease.
    public bool CanDispatchHere()
    {
        if (!ReferenceEquals(Thread.CurrentThread, owner)) return false;
        lock (gate) return !active;
    }
    public Outcome RunOne(int timeoutMillis, Action<ulong> consume)
    {
        if (!ReferenceEquals(Thread.CurrentThread, owner)) return Outcome.Foreign;
        ArgumentOutOfRangeException.ThrowIfNegative(timeoutMillis);
        ArgumentNullException.ThrowIfNull(consume);
        long start = Stopwatch.GetTimestamp();
        int i; ulong value;
        lock (gate)
        {
            if (active) return Outcome.Busy;
            while (queued == 0 && !(sealedPump && live == 0))
            {
                double remaining = timeoutMillis - Stopwatch.GetElapsedTime(start).TotalMilliseconds;
                if (remaining <= 0) return Outcome.Timeout;
                Monitor.Wait(gate, (int)Math.Ceiling(remaining));
            }
            if (queued == 0) return Outcome.Drained;
            i = ready[head]; head = Advance(head); queued--;
            value = values[i]; phases[i] = Phase.Running; active = true;
        }
        try { consume(value); return Outcome.Ran; }
        finally { lock (gate) { Release(i); active = false; Monitor.Pulse(gate); } }
    }
}

internal static class Program
{
    private static void Check(bool ok) { if (!ok) throw new InvalidOperationException("invariant"); }
    private static OwnerCompletionPump.Ticket Reserve(OwnerCompletionPump p) =>
        p.Reserve() ?? throw new InvalidOperationException("unexpected backpressure");
    private static void Unexpected(ulong _) => throw new InvalidOperationException("unexpected callback");
    private static void Lifecycle()
    {
        var p = new OwnerCompletionPump(1); var q = new OwnerCompletionPump(1);
        var a = Reserve(p); Check(p.Reserve() is null);
        Check(!q.Complete(a, 1) && !q.Cancel(a) && !p.Cancel(default(OwnerCompletionPump.Ticket)) && !p.Complete(null, 0));
        Check(p.Cancel(a)); var b = Reserve(p);
        Check(!p.Complete(a, 1) && !p.Cancel(a) && p.Complete(b, 42) && !p.Cancel(b));
        Check(Task.Run(() => p.RunOne(0, Unexpected)).Result == OwnerCompletionPump.Outcome.Foreign);
        Check(p.RunOne(0, v => {
            Check(v == 42 && p.Reserve() is null);
            Check(p.RunOne(0, Unexpected) == OwnerCompletionPump.Outcome.Busy);
        }) == OwnerCompletionPump.Outcome.Ran);
        var c = Reserve(p); Check(p.Complete(c, 5));
        try { p.RunOne(0, _ => throw new ApplicationException("callback")); throw new InvalidOperationException(); }
        catch (ApplicationException ex) { Check(ex.Message == "callback"); }
        var d = Reserve(p); p.Seal(); Check(p.Reserve() is null);
        Check(p.RunOne(0, Unexpected) == OwnerCompletionPump.Outcome.Timeout);
        Check(p.Complete(d, 7)); Check(p.RunOne(0, v => Check(v == 7)) == OwnerCompletionPump.Outcome.Ran);
        Check(p.RunOne(0, Unexpected) == OwnerCompletionPump.Outcome.Drained);
        var wake = new OwnerCompletionPump(1); var e = Reserve(wake); wake.Seal();
        var cancel = Task.Run(() => Check(wake.Cancel(e)));
        Check(wake.RunOne(2000, Unexpected) == OwnerCompletionPump.Outcome.Drained); cancel.Wait();
    }
    private static void BoundariesAndChurn()
    {
        var p = new OwnerCompletionPump(1, (1UL << 63) - 2);
        var a = Reserve(p); Check(p.Cancel(a)); var b = Reserve(p);
        Check(!p.Complete(a, 1) && p.Cancel(b)); var c = Reserve(p); Check(p.Complete(c, 42));
        Check(p.RunOne(0, v => Check(v == 42)) == OwnerCompletionPump.Outcome.Ran);
        var e = new OwnerCompletionPump(2, ulong.MaxValue - 1);
        var x = Reserve(e); var y = Reserve(e); Check(e.Reserve() is null);
        Check(e.Cancel(x) && e.Complete(y, 7) && e.Reserve() is null);
        Check(e.RunOne(0, v => Check(v == 7)) == OwnerCompletionPump.Outcome.Ran);
        Check(e.Reserve() is null && !e.Complete(x, 9) && !e.Cancel(y));
        e.Seal(); Check(e.RunOne(0, Unexpected) == OwnerCompletionPump.Outcome.Drained);
        var none = new OwnerCompletionPump(2, ulong.MaxValue); Check(none.Reserve() is null);
        none.Seal(); Check(none.RunOne(0, Unexpected) == OwnerCompletionPump.Outcome.Drained);
        var pump = new OwnerCompletionPump(64);
        OwnerCompletionPump.Ticket[] old = [];
        for (int round = 0; round < 1024; round++)
        {
            var tickets = new OwnerCompletionPump.Ticket[64];
            for (int i = 0; i < 64; i++) tickets[i] = Reserve(pump);
            Check(pump.Reserve() is null);
            foreach (var ticket in old) Check(!pump.Complete(ticket, 99) && !pump.Cancel(ticket));
            for (int i = 0; i < 64; i++)
                Check(i % 2 == 0 ? pump.Cancel(tickets[i]) : pump.Complete(tickets[i], (ulong)i));
            for (int i = 1; i < 64; i += 2)
            {
                ulong expected = (ulong)i;
                Check(pump.RunOne(0, v => Check(v == expected)) == OwnerCompletionPump.Outcome.Ran);
            }
            old = tickets;
        }
        pump.Seal(); Check(pump.RunOne(0, Unexpected) == OwnerCompletionPump.Outcome.Drained);
    }
    private static void Concurrent()
    {
        for (int i = 0; i < 256; i++)
        {
            var p = new OwnerCompletionPump(1); var ticket = Reserve(p);
            var a = Task.Run(() => p.Complete(ticket, 11)); var b = Task.Run(() => p.Cancel(ticket));
            Task.WaitAll(a, b); Check(a.Result != b.Result); p.Seal();
            var outcome = p.RunOne(0, v => Check(v == 11));
            Check(outcome == (a.Result ? OwnerCompletionPump.Outcome.Ran : OwnerCompletionPump.Outcome.Drained));
            Check(p.RunOne(0, Unexpected) == OwnerCompletionPump.Outcome.Drained);
        }
        var pump = new OwnerCompletionPump(8);
        var workers = new Task[4];
        for (int p = 0; p < 4; p++)
        {
            int id = p;
            workers[p] = Task.Run(() => {
                for (int n = 1; n <= 5000; n++)
                {
                    OwnerCompletionPump.Ticket? ticket;
                    while ((ticket = pump.Reserve()) is null) Thread.Yield();
                    Check(pump.Complete(ticket, ((ulong)id << 32) | (uint)n));
                }
            });
        }
        var seen = new int[4];
        for (int i = 0; i < 20000; i++)
            Check(pump.RunOne(10000, v => {
                int id = (int)(v >> 32); Check((uint)id < 4 && (v & uint.MaxValue) == (ulong)++seen[id]);
            }) == OwnerCompletionPump.Outcome.Ran);
        Task.WaitAll(workers); foreach (int n in seen) Check(n == 5000);
        pump.Seal(); Check(pump.RunOne(0, Unexpected) == OwnerCompletionPump.Outcome.Drained);
    }
    // Count only the current thread during a warmed single-owner path.
    // No timing assertion or claim about other threads, initialization, contention or exceptions.
    private static void AllocationProbe()
    {
        var pump = new OwnerCompletionPump(1);
        ulong observed = 0;
        Action<ulong> consume = v => observed = v;
        void Batch(int count)
        {
            for (int i=0;i<count;i++)
            {
                var t=Reserve(pump);
                Check(pump.Complete(t,(ulong)i));
                Check(pump.RunOne(0,consume)==OwnerCompletionPump.Outcome.Ran);
                Check(observed==(ulong)i);
                var c=Reserve(pump);
                Check(pump.Cancel(c));
                Check(!pump.Complete(c,0));
            }
        }
        Batch(32768);
        _=GC.GetAllocatedBytesForCurrentThread();
        long before=GC.GetAllocatedBytesForCurrentThread();
        Batch(65536);
        long allocated=GC.GetAllocatedBytesForCurrentThread()-before;
        Check(allocated==0);
        pump.Seal();Check(pump.RunOne(0,Unexpected)==OwnerCompletionPump.Outcome.Drained);
        Console.WriteLine($"DOTNET_OWNER_VALUE_TICKET_PASS reservations=131072 completions=65536 cancellations=65536 thread_allocated_bytes={allocated}");
    }
    private static void Main()
    {
        Lifecycle(); BoundariesAndChurn(); Concurrent(); OwnerCompletionDifferential.Run(); AllocationProbe();
        Console.WriteLine("DOTNET_OWNER_PUMP_PASS completions=20000 races=256 reservations=65536 boundary_cases=3");
    }
}
