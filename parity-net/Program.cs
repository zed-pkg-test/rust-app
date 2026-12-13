using Ores.Net.Runtime;
using L = Ores.Net.Runtime.ProtocolSessionLedgerV1;

static class Program
{
    private sealed class Opened { }
    private sealed class Closed { }
    private enum Op { Open, Close, Admit, Commit, Reply, Wrong, Cancel, Complete, Abort, Restart }
    private readonly record struct State(int A, int B, int Generation);
    private readonly record struct Event(int Site, Op Operation);
    private static void Check(bool ok)
    {
        if (!ok) throw new InvalidOperationException("protocol ledger invariant");
    }
    private static T Need<T>(T? value) where T : class =>
        value ?? throw new InvalidOperationException("expected authority");
    private static L Make(long limit = 2) => new("Unopened", "Closed", 2, limit,
        new L.Rule("Unopened", "Open", "Opened", typeof(Opened)),
        new L.Rule("Opened", "Close", "Closed", typeof(Closed)));
    private static L Loop(long limit, int capacity) => new("Start", "End", capacity, limit,
        new L.Rule("Start", "Read", "Start", typeof(Opened)),
        new L.Rule("Start", "Close", "End", typeof(Closed)));
    private static (State, bool) Oracle(State state, Event e)
    {
        if (e.Operation == Op.Restart)
            return (new State(9, 9, Math.Min(2, state.Generation + 1)), state.Generation == 0);
        int old = e.Site == 0 ? state.A : state.B;
        int next = e.Operation switch
        {
            Op.Open when old == 0 => 1,
            Op.Close when old == 4 => 5,
            Op.Admit when old is 1 or 5 => old + 1,
            Op.Commit when old is 2 or 6 => old + 1,
            Op.Reply when old is 3 or 7 => old + 1,
            Op.Cancel when old is 1 or 2 or 3 or 5 or 6 or 7 => 9,
            Op.Complete when old == 8 => 9,
            Op.Abort when old is 0 or 4 or 8 => 9,
            _ => old
        };
        return (e.Site == 0 ? state with { A = next } : state with { B = next }, old != next);
    }
    private sealed class Replay
    {
        private readonly L _ledger = Make();
        private readonly L.Handle[] _h;
        private readonly L.Pending?[] _p = new L.Pending?[2];
        private readonly bool[] _closing = new bool[2];
        public Replay() { _h = [Need(_ledger.Open()), Need(_ledger.Open())]; }
        public bool Apply(Event e, State before)
        {
            int i = e.Site;
            switch (e.Operation)
            {
                case Op.Open: case Op.Close:
                    var p = _ledger.Prepare(_h[i], e.Operation == Op.Open ? "Open" : "Close");
                    if (p is null) return false;
                    _p[i] = p; _closing[i] = e.Operation == Op.Close; return true;
                case Op.Admit: return _ledger.Admit(_p[i]);
                case Op.Commit: return _ledger.Commit(_p[i]);
                case Op.Reply:
                    var h = _ledger.Reply(_p[i], _closing[i] ? typeof(Closed) : typeof(Opened));
                    if (h is null) return false;
                    Check(h.State == (_closing[i] ? "Closed" : "Opened")); _h[i] = h; return true;
                case Op.Wrong: return _ledger.Reply(_p[i], _closing[i] ? typeof(Opened) : typeof(Closed)) is not null;
                case Op.Cancel:
                    int old = i == 0 ? before.A : before.B;
                    var expected = old switch
                    {
                        1 or 5 => L.Cancellation.NotAdmitted,
                        2 or 6 => L.Cancellation.OutcomeUnknown,
                        3 or 7 => L.Cancellation.Committed,
                        _ => L.Cancellation.Rejected
                    };
                    var actual = _ledger.CancelOutcome(_p[i]);
                    Check(expected == actual); return actual != L.Cancellation.Rejected;
                case Op.Complete: return _ledger.Complete(_h[i]);
                case Op.Abort: return _ledger.Abort(_h[i]);
                case Op.Restart: return _ledger.Restart();
                default: throw new InvalidOperationException();
            }
        }
    }
    private static void Differential()
    {
        var events = new List<Event>();
        for (int i = 0; i < 2; i++)
            for (int j = 0; j < (int)Op.Restart; j++) events.Add(new(i, (Op)j));
        events.Add(new(0, Op.Restart));
        var initial = new State(0, 0, 0);
        var seen = new HashSet<State> { initial };
        var queue = new List<(State State, Event[] Trace)> { (initial, []) };
        int edges = 0, accepted = 0;
        for (int i = 0; i < queue.Count; i++)
        {
            var item = queue[i];
            foreach (var e in events)
            {
                var r = new Replay(); var s = initial;
                foreach (var prev in item.Trace)
                {
                    var (next, ok) = Oracle(s, prev);
                    Check(r.Apply(prev, s) == ok); s = next;
                }
                Check(s == item.State);
                var (after, success) = Oracle(s, e);
                Check(r.Apply(e, s) == success);
                edges++; if (success) accepted++;
                if (seen.Add(after)) queue.Add((after, [.. item.Trace, e]));
            }
        }
        Check(seen.Count == 102 && edges == 1938 && accepted == 460);
        Console.WriteLine("PASS .NET ledger states=102 edges=1938 accepted=460 HOST_ONLY");
    }
    private static void RestartMatrix()
    {
        int cases = 0;
        for (long limit = 1; limit <= 4; limit++)
        for (long generation = 1; generation <= limit; generation++)
        for (int phase = 0; phase < 4; phase++)
        {
            var l = Loop(limit, 1);
            for (long i = 1; i < generation; i++) Check(l.Restart());
            for (long i = 1; i < limit; i++) Check(l.Abort(Need(l.Open())));
            var h = Need(l.Open()); L.Pending? p = null;
            if (phase >= 1) p = Need(l.Prepare(h, "Close"));
            if (phase >= 2) Check(l.Admit(p));
            if (phase >= 3) Check(l.Commit(p));
            Check(l.Restart() == (generation < limit));
            var fresh = l.Open(); Check((fresh is not null) == (generation < limit));
            L.Pending? next = null;
            if (fresh is not null) { next = Need(l.Prepare(fresh, "Close")); Check(l.Admit(next) && l.Commit(next)); }
            Check(l.Prepare(h, "Close") is null && !l.Abort(h) && !l.Complete(h));
            Check(!l.Admit(p) && !l.Commit(p) && !l.Cancel(p) && l.Reply(p, typeof(Closed)) is null);
            if (next is not null) { var terminal = Need(l.Reply(next, typeof(Closed))); Check(l.Complete(terminal) && !l.Complete(terminal)); }
            if (generation == limit) Check(!l.Restart() && l.Open() is null);
            cases++;
        }
        for (long limit = 2; limit <= 4; limit++)
        {
            var l = Loop(limit, 1);
            for (long i = 1; i < limit; i++) Check(l.Restart());
            Check(!l.Restart() && l.Open() is null && !l.Restart()); cases++;
        }
        Check(cases == 43);
        Console.WriteLine("PASS restart matrix cases=43 HOST_ONLY");
    }
    private static void OrdinalMatrix()
    {
        int cases = 0;
        for (long limit = 1; limit <= 4; limit++)
        {
            foreach (bool terminal in new[] { false, true })
            {
                var l = Loop(limit, 2); var h = Need(l.Open()); L.Pending? previous = null;
                for (long i = 1; i <= limit; i++)
                {
                    bool close = terminal && i == limit;
                    var p = Need(l.Prepare(h, close ? "Close" : "Read"));
                    Check(!l.Abort(h) && l.Admit(p) && l.Commit(p));
                    Check(l.Reply(previous, typeof(Opened)) is null && !l.Cancel(previous));
                    h = Need(l.Reply(p, close ? typeof(Closed) : typeof(Opened))); previous = p;
                }
                Check(l.Reply(previous, terminal ? typeof(Closed) : typeof(Opened)) is null && !l.Cancel(previous));
                if (terminal) Check(l.Complete(h) && !l.Complete(h));
                else Check(l.Prepare(h, "Unknown") is null && l.Prepare(h, "Read") is null && !l.Abort(h) && !l.Complete(h));
                var fresh = l.Open(); Check((fresh is not null) == (limit > 1));
                if (fresh is not null)
                {
                    var p = Need(l.Prepare(fresh, "Close")); Check(l.Admit(p) && l.Commit(p));
                    Check(l.Complete(Need(l.Reply(p, typeof(Closed)))));
                }
                cases++;
            }
            var single = Loop(limit, 1); var owner = Need(single.Open());
            for (long i = 0; i < limit; i++)
            {
                var p = Need(single.Prepare(owner, "Read")); Check(single.Admit(p) && single.Commit(p));
                owner = Need(single.Reply(p, typeof(Opened)));
            }
            Check(single.Prepare(owner, "Unknown") is null && single.Abort(owner) && !single.Abort(owner)); cases++;
        }
        Check(cases == 12);
        Console.WriteLine("PASS ordinal matrix cases=12 HOST_ONLY");
    }
    private static void Boundaries()
    {
        var valid = new L.Rule("Start", "Close", "End", typeof(Closed));
        void Reject(string start, string end, params L.Rule[] graph)
        {
            try { _ = new L(start, end, 1, 3, graph); }
            catch (ArgumentException) { return; }
            throw new InvalidOperationException("bad graph admitted");
        }
        Reject("", "End", valid); Reject("Start", "", valid); Reject("Start", "Start", valid);
        Reject("Start", "End", valid with { From = "" });
        Reject("Start", "End", valid with { Request = "" });
        Reject("Start", "End", valid with { To = "" });
        Reject("Start", "End", valid with { From = "End" });
        Reject("Start", "End", valid, valid);
        var l = Make(); var other = Make();
        var h = Need(l.Open()); var foreign = Need(other.Open());
        Check(l.Prepare(foreign, "Open") is null && !other.Abort(h));
        var p = Need(l.Prepare(h, "Open")); Check(!other.Admit(p) && !other.Commit(p));
        Check(other.Reply(p, typeof(Opened)) is null && !other.Cancel(p));
        Check(l.CancelOutcome(p) == L.Cancellation.NotAdmitted && !l.Cancel(p));
    }
    // Match every scalar identifier and phase across two independent ledgers.
    // The foreign ticket must still fail before either local ticket is settled.
    private static void CollidingAuthorities()
    {
        int cases = 0;
        for (long limit = 1; limit <= 4; limit++)
        for (long generation = 1; generation <= limit; generation++)
        {
            var l = Loop(limit, 1); var m = Loop(limit, 1);
            for (long i = 1; i < generation; i++) Check(l.Restart() && m.Restart());
            var h = Need(l.Open()); var foreign = Need(m.Open());
            Check(l.Prepare(foreign, "Read") is null && m.Prepare(h, "Read") is null);
            for (long ordinal = 1; ordinal <= limit; ordinal++)
            {
                var p = Need(l.Prepare(h, "Read")); var q = Need(m.Prepare(foreign, "Read"));
                Check(!l.Admit(q) && !m.Admit(p));
                Check(l.Admit(p) && m.Admit(q));
                Check(!l.Commit(q) && !m.Commit(p));
                Check(l.Commit(p) && m.Commit(q));
                Check(l.Reply(q, typeof(Opened)) is null && m.Reply(p, typeof(Opened)) is null);
                Check(l.CancelOutcome(q) == L.Cancellation.Rejected && m.CancelOutcome(p) == L.Cancellation.Rejected);
                Check(l.Reply(p, typeof(Closed)) is null && m.Reply(q, typeof(Closed)) is null);
                h = Need(l.Reply(p, typeof(Opened))); foreign = Need(m.Reply(q, typeof(Opened)));
                Check(!l.Abort(foreign) && !m.Abort(h));
                cases++;
            }
            Check(l.Abort(h) && m.Abort(foreign));
        }
        Check(cases == 30);
        Console.WriteLine("PASS colliding authority cases=30 HOST_ONLY");
    }
    private static void CapacityMatrix()
    {
        int cases = 0;
        for (int capacity = 1; capacity <= 4; capacity++)
        for (int extra = 1; extra <= 4; extra++)
        for (int settlement = 0; settlement < 5; settlement++)
        {
            var l = Loop(capacity + extra, capacity);
            var handles = new List<L.Handle>();
            for (int i = 0; i < capacity; i++) handles.Add(Need(l.Open()));
            for (int i = 0; i < 3; i++) Check(l.Open() is null);
            var victim = handles[^1]; handles.RemoveAt(handles.Count - 1);
            if (settlement == 0) Check(l.Abort(victim));
            else
            {
                var p = Need(l.Prepare(victim, "Close"));
                Check(l.Open() is null);
                if (settlement >= 2) Check(l.Admit(p) && l.Open() is null);
                if (settlement >= 3) Check(l.Commit(p) && l.Open() is null);
                if (settlement == 4)
                {
                    var h = Need(l.Reply(p, typeof(Closed)));
                    Check(l.Open() is null && l.Complete(h));
                }
                else
                {
                    var expected = settlement switch
                    {
                        1 => L.Cancellation.NotAdmitted,
                        2 => L.Cancellation.OutcomeUnknown,
                        _ => L.Cancellation.Committed
                    };
                    Check(l.CancelOutcome(p) == expected);
                }
                Check(!l.Cancel(p) && l.Reply(p, typeof(Closed)) is null);
            }
            Check(!l.Abort(victim));
            for (int i = 0; i < extra; i++)
            {
                var h = Need(l.Open());
                Check(l.Open() is null && l.Abort(h));
            }
            Check(l.Open() is null);
            foreach (var h in handles)
            {
                var p = Need(l.Prepare(h, "Close"));
                Check(l.Admit(p) && l.Commit(p));
                Check(l.Complete(Need(l.Reply(p, typeof(Closed)))));
            }
            Check(l.Open() is null);
            cases++;
        }
        Check(cases == 80);
        Console.WriteLine("PASS capacity matrix cases=80 HOST_ONLY");
    }
    private static void Race(Action left, Action right)
    {
        using var gate = new Barrier(2);
        var a = new Thread(() => { gate.SignalAndWait(); left(); });
        var b = new Thread(() => { gate.SignalAndWait(); right(); });
        a.Start(); b.Start(); a.Join(); b.Join();
    }
    private static void Races()
    {
        for (int i = 0; i < 200; i++)
        {
            var l = Make(); var p = Need(l.Prepare(Need(l.Open()), "Open"));
            Check(l.Admit(p) && l.Commit(p));
            bool replied = false, cancelled = false;
            Race(() => replied = l.Reply(p, typeof(Opened)) is not null, () => cancelled = l.Cancel(p));
            Check(replied != cancelled && l.Reply(p, typeof(Opened)) is null);
            var m = Make(); var q = Need(m.Prepare(Need(m.Open()), "Open")); Check(m.Admit(q));
            bool committed = false; var outcome = L.Cancellation.Rejected;
            Race(() => committed = m.Commit(q), () => outcome = m.CancelOutcome(q));
            Check(outcome == (committed ? L.Cancellation.Committed : L.Cancellation.OutcomeUnknown));
            Check(m.Reply(q, typeof(Opened)) is null);
            var n = Make(); var t = Need(n.Prepare(Need(n.Open()), "Open")); Check(n.Admit(t) && n.Commit(t));
            L.Handle? successor = null; bool restarted = false;
            Race(() => successor = n.Reply(t, typeof(Opened)), () => restarted = n.Restart());
            Check(restarted && n.Reply(t, typeof(Opened)) is null);
            if (successor is not null) Check(n.Prepare(successor, "Close") is null);
            Check(n.Prepare(Need(n.Open()), "Open") is not null);
        }
        Console.WriteLine("PASS .NET settlement/commit/restart races=600 HOST_ONLY");
    }
    private static void CapacityRaces()
    {
        for (int n = 0; n < 100; n++)
        {
            foreach (bool lastId in new[] { false, true })
            {
                var l = Loop(lastId ? 1 : 3, lastId ? 2 : 1);
                L.Handle? a = null, b = null;
                Race(() => a = l.Open(), () => b = l.Open());
                Check((a is not null) != (b is not null));
                Check(l.Open() is null && l.Abort(Need(a ?? b)));
                for (int i = 0; i < (lastId ? 0 : 2); i++) Check(l.Abort(Need(l.Open())));
                Check(l.Open() is null);
            }
            foreach (bool full in new[] { false, true })
            {
                var l = Loop(3, full ? 1 : 2); var old = Need(l.Open());
                L.Handle? fresh = null; bool settled = false;
                Race(() => fresh = l.Open(), () => settled = l.Abort(old));
                Check(settled && !l.Abort(old));
                if (!full) Check(fresh is not null);
                if (fresh is not null) Check(l.Abort(fresh));
                for (int i = 0; i < (fresh is not null ? 1 : 2); i++) Check(l.Abort(Need(l.Open())));
                Check(l.Open() is null);
            }
        }
        Console.WriteLine("PASS capacity races=400 HOST_ONLY");
    }

    private static void AuthorityRaces()
    {
        for (int i = 0; i < 100; i++)
        {
            var l = Loop(3, 1); var h = Need(l.Open());
            L.Pending? a = null, b = null;
            Race(() => a = l.Prepare(h, "Read"), () => b = l.Prepare(h, "Read"));
            Check((a is not null) != (b is not null));
            var p = Need(a ?? b);
            Check(!l.Abort(h) && l.Open() is null);
            bool admitted = false; var outcome = L.Cancellation.Rejected;
            Race(() => admitted = l.Admit(p), () => outcome = l.CancelOutcome(p));
            Check(outcome == (admitted ? L.Cancellation.OutcomeUnknown : L.Cancellation.NotAdmitted));
            Check(!l.Admit(p) && !l.Commit(p) && !l.Cancel(p));
            h = Need(l.Open()); L.Pending? pending = null; bool aborted = false;
            Race(() => pending = l.Prepare(h, "Read"), () => aborted = l.Abort(h));
            Check((pending is not null) != aborted);
            if (pending is not null) Check(l.Cancel(pending));
            Check(l.Abort(Need(l.Open())) && l.Open() is null);
            var m = Loop(2, 1); var q = Need(m.Prepare(Need(m.Open()), "Read"));
            bool r = false, t = false;
            Race(() => r = m.Restart(), () => t = m.Restart());
            Check(r != t && m.Open() is null && !m.Restart() && !m.Admit(q) && !m.Cancel(q));
        }
        Console.WriteLine("PASS authority races=400 HOST_ONLY");
    }


    private enum LifeOp { Admit, Commit, Reply, Wrong, Cancel, Complete, Restart }
    private enum LifeOut { No, Yes, End, InvalidReply, NotAdmitted, Unknown, Committed, Rejected }
    private readonly record struct LifeEvent(LifeOp Op, int Site, int Start, int Finish, LifeOut Out);
    private static (int A, int B, LifeOut Out) LifeStep(int a, int b, LifeEvent e)
    {
        if (e.Op == LifeOp.Restart) return (5, 5, LifeOut.Yes);
        int old = e.Site == 0 ? a : b, next = old;
        LifeOut result = LifeOut.No;
        switch (e.Op)
        {
            case LifeOp.Admit when old == 1: next = 2; result = LifeOut.Yes; break;
            case LifeOp.Commit when old == 2: next = 3; result = LifeOut.Yes; break;
            case LifeOp.Reply when old == 3: next = 4; result = LifeOut.End; break;
            case LifeOp.Cancel:
                result = old switch
                {
                    1 => LifeOut.NotAdmitted, 2 => LifeOut.Unknown, 3 => LifeOut.Committed,
                    _ => LifeOut.Rejected
                };
                if (result != LifeOut.Rejected) next = 5;
                break;
            case LifeOp.Complete when old == 4: next = 5; result = LifeOut.Yes; break;
        }
        return e.Site == 0 ? (next, b, result) : (a, next, result);
    }
    private static bool LifeAccepts(IReadOnlyList<LifeEvent> h, int a, int b)
    {
        Check(h.Count <= 20);
        bool Search(int x, int y, int used)
        {
            if (used == (1 << h.Count) - 1) return true;
            for (int i = 0; i < h.Count; i++)
            {
                int bit = 1 << i;
                if ((used & bit) != 0) continue;
                bool ready = true;
                for (int j = 0; j < h.Count; j++)
                    if ((used & (1 << j)) == 0 && h[j].Finish < h[i].Start) ready = false;
                if (!ready) continue;
                var next = LifeStep(x, y, h[i]);
                if (next.Out == h[i].Out && Search(next.A, next.B, used | bit)) return true;
            }
            return false;
        }
        return Search(a, b, 0);
    }
    private static void LifeControls()
    {
        Check(!LifeAccepts([new(LifeOp.Commit,0,0,1,LifeOut.Yes)],1,1));
        Check(!LifeAccepts([new(LifeOp.Reply,0,0,1,LifeOut.End),new(LifeOp.Reply,0,2,3,LifeOut.End)],3,3));
        Check(!LifeAccepts([new(LifeOp.Cancel,0,0,1,LifeOut.NotAdmitted)],3,3));
        Check(!LifeAccepts([new(LifeOp.Wrong,0,0,1,LifeOut.End)],3,3));
        Check(!LifeAccepts([new(LifeOp.Cancel,0,0,1,LifeOut.Committed),new(LifeOp.Commit,1,2,3,LifeOut.No)],3,2));
        Check(!LifeAccepts([new(LifeOp.Restart,0,0,1,LifeOut.Yes),new(LifeOp.Reply,1,2,3,LifeOut.End)],3,3));
        Check(LifeAccepts([new(LifeOp.Commit,0,0,3,LifeOut.Yes),new(LifeOp.Cancel,0,1,2,LifeOut.Committed)],2,1));
        Check(LifeAccepts([new(LifeOp.Commit,0,0,3,LifeOut.No),new(LifeOp.Cancel,0,1,2,LifeOut.Unknown)],2,1));
    }
    private static void LifeSample(int a, int b, int x, int y, int z)
    {
        var l = new L("Start","End",2,8,new L.Rule("Start","go","End",typeof(Closed)));
        L.Pending[] p = [Need(l.Prepare(Need(l.Open()),"go")),Need(l.Prepare(Need(l.Open()),"go"))];
        for (int i = 0; i < 2; i++)
        {
            int phase = i == 0 ? a : b;
            if (phase >= 2) Check(l.Admit(p[i]));
            if (phase >= 3) Check(l.Commit(p[i]));
        }
        int clock = 0;
        LifeOut Yes(bool ok) => ok ? LifeOut.Yes : LifeOut.No;
        (LifeEvent Event, L.Handle? Returned) Call(LifeOp op, int site, L.Handle? terminal)
        {
            int start = Interlocked.Increment(ref clock);
            L.Handle? returned = null;
            LifeOut result;
            switch (op)
            {
                case LifeOp.Admit: result = Yes(l.Admit(p[site])); break;
                case LifeOp.Commit: result = Yes(l.Commit(p[site])); break;
                case LifeOp.Reply: case LifeOp.Wrong:
                    returned = l.Reply(p[site],op == LifeOp.Reply ? typeof(Closed) : typeof(Opened));
                    result = returned is null ? LifeOut.No : returned.State == "End" ? LifeOut.End : LifeOut.InvalidReply;
                    break;
                case LifeOp.Cancel:
                    result = l.CancelOutcome(p[site]) switch
                    {
                        L.Cancellation.Rejected => LifeOut.Rejected,
                        L.Cancellation.NotAdmitted => LifeOut.NotAdmitted,
                        L.Cancellation.OutcomeUnknown => LifeOut.Unknown,
                        L.Cancellation.Committed => LifeOut.Committed,
                        _ => throw new InvalidOperationException("unknown cancellation")
                    }; break;
                case LifeOp.Complete: result = Yes(l.Complete(terminal)); break;
                case LifeOp.Restart: result = Yes(l.Restart()); break;
                default: throw new InvalidOperationException("unknown operation");
            }
            return (new(op,site,start,Interlocked.Increment(ref clock),result),returned);
        }
        // Fixed pending authority in each worker; returned handles become visible only after join.
        using var gate = new Barrier(3);
        int[] choices = [x,y,z];
        var observations = new (LifeEvent Event,L.Handle? Returned)[3];
        var errors = new Exception?[3];
        void Worker(int i)
        {
            try
            {
                gate.SignalAndWait();
                int c = choices[i];
                observations[i] = c == 10 ? Call(LifeOp.Restart,0,null) : Call((LifeOp)(c % 5),c / 5,null);
            }
            catch (Exception ex) { errors[i] = ex; }
        }
        var threads = new[] {new Thread(() => Worker(0)),new Thread(() => Worker(1)),new Thread(() => Worker(2))};
        foreach (var t in threads) t.Start();
        foreach (var t in threads) t.Join();
        foreach (var error in errors) if (error is not null) throw new InvalidOperationException("worker failed",error);
        var h = new List<LifeEvent>();
        var terminal = new L.Handle?[2];
        void Record((LifeEvent Event,L.Handle? Returned) item)
        {
            h.Add(item.Event);
            if (item.Returned is not null)
            {
                Check(terminal[item.Event.Site] is null);
                terminal[item.Event.Site] = item.Returned;
            }
        }
        foreach (var item in observations) Record(item);
        LifeOp[] residual = [LifeOp.Admit,LifeOp.Commit,LifeOp.Wrong,LifeOp.Reply,LifeOp.Cancel,LifeOp.Complete,LifeOp.Complete];
        for (int i = 0; i < 2; i++)
            foreach (var op in residual) Record(Call(op,i,terminal[i]));
        if (!LifeAccepts(h,a,b)) throw new InvalidOperationException("no legal lifecycle serialization: " + string.Join(";",h));
        var first = Need(l.Open()); var second = Need(l.Open());
        Check(l.Open() is null && l.Abort(first) && l.Abort(second));
    }
    private static void TwoSessionLifecycleHistories()
    {
        LifeControls();
        int cases = 0;
        for (int a = 1; a <= 3; a++) for (int b = 1; b <= 3; b++)
            for (int x = 0; x < 11; x++) for (int y = 0; y < 11; y++) for (int z = 0; z < 11; z++)
            { LifeSample(a,b,x,y,z); cases++; }
        Check(cases == 11979);
        Console.WriteLine("PASS two-session histories=11979 negative=6 positive=2 HOST_ONLY");
    }

    public static void Main()
    {
        Boundaries(); Differential(); RestartMatrix(); OrdinalMatrix(); CollidingAuthorities(); CapacityMatrix(); Races(); CapacityRaces(); AuthorityRaces(); TwoSessionLifecycleHistories();
        Console.WriteLine("ATTO_PROTOCOL_HOST_ONLY_PASS");
        Console.WriteLine("ATTO_PROTOCOL_GUEST_NOT_EXECUTED");
    }
}
