namespace Ores.Net.Runtime;

/// <summary>Trusted host-only unary session ledger. Not connected to guest lowering,
/// mailbox admission or durable resource commit. Type equality is a nominal host
/// descriptor, not proof of message authentication. All authority changes are locked.</summary>
public sealed class ProtocolSessionLedgerV1
{
    public sealed record Rule(string From, string Request, string To, Type Reply);
    public sealed class Handle
    {
        internal Handle(long session, long generation, string state)
        { Session = session; Generation = generation; State = state; }
        internal long Session { get; }
        internal long Generation { get; }
        public string State { get; }
    }
    public sealed class Pending
    {
        internal Pending(long session, long generation, long ordinal, Rule rule)
        { Session = session; Generation = generation; Ordinal = ordinal; Edge = rule; }
        internal long Session { get; }
        internal long Generation { get; }
        internal long Ordinal { get; }
        internal Rule Edge { get; }
    }
    public enum Cancellation { Rejected, NotAdmitted, OutcomeUnknown, Committed }
    private enum Phase { Prepared, Admitted, Committed }
    private sealed class Slot(Handle handle)
    {
        public long Ordinal;
        public Handle? Owner = handle;
        public Pending? Ticket;
        public Phase Stage;
    }
    private readonly object _gate = new();
    private readonly Dictionary<long, Slot> _slots = new();
    private readonly Dictionary<(string, string), Rule> _rules = new();
    private readonly string _initial, _terminal;
    private readonly int _capacity;
    private readonly long _limit;
    private long _generation = 1, _lastSession;
    private bool _retired;

    public ProtocolSessionLedgerV1(string initial, string terminal, int capacity, long limit, params Rule[] graph)
    {
        if (string.IsNullOrEmpty(initial) || string.IsNullOrEmpty(terminal) || initial == terminal ||
            capacity is < 1 or > 256 || limit < 1 || graph is null || graph.Length > 256)
            throw new ArgumentException("invalid graph or bounds");
        foreach (var rule in graph)
        {
            if (rule is null || string.IsNullOrEmpty(rule.From) || string.IsNullOrEmpty(rule.Request) ||
                string.IsNullOrEmpty(rule.To) || rule.Reply is null || rule.From == terminal ||
                !_rules.TryAdd((rule.From, rule.Request), rule))
                throw new ArgumentException("invalid or duplicate transition");
        }
        _initial = initial; _terminal = terminal; _capacity = capacity; _limit = limit;
    }
    public Handle? Open()
    {
        lock (_gate)
        {
            if (_retired || _slots.Count >= _capacity || _lastSession >= _limit) return null;
            long id = checked(_lastSession + 1);
            var handle = new Handle(id, _generation, _initial);
            _slots.Add(id, new Slot(handle));
            _lastSession = id;
            return handle;
        }
    }
    private Slot? Owned(Handle? h) =>
        !_retired && h is not null && h.Generation == _generation &&
        _slots.TryGetValue(h.Session, out var slot) && ReferenceEquals(slot.Owner, h) ? slot : null;
    private Slot? PendingSlot(Pending? p) =>
        !_retired && p is not null && p.Generation == _generation &&
        _slots.TryGetValue(p.Session, out var slot) && slot.Ordinal == p.Ordinal &&
        ReferenceEquals(slot.Ticket, p) ? slot : null;

    public Pending? Prepare(Handle? h, string request)
    {
        lock (_gate)
        {
            var slot = Owned(h);
            if (h is null || slot is null || !_rules.TryGetValue((h.State, request), out var rule)) return null;
            // Unknown requests leave authority untouched even at the limit.
            if (slot.Ordinal >= _limit) { _slots.Remove(h.Session); return null; }
            long ordinal = checked(slot.Ordinal + 1);
            var p = new Pending(h.Session, _generation, ordinal, rule);
            slot.Ordinal = ordinal; slot.Owner = null; slot.Ticket = p; slot.Stage = Phase.Prepared;
            return p;
        }
    }
    private bool Advance(Pending? p, Phase from, Phase to)
    {
        lock (_gate)
        {
            var slot = PendingSlot(p);
            if (slot is null || slot.Stage != from) return false;
            slot.Stage = to; return true;
        }
    }
    public bool Admit(Pending? p) => Advance(p, Phase.Prepared, Phase.Admitted);
    public bool Commit(Pending? p) => Advance(p, Phase.Admitted, Phase.Committed);
    public Handle? Reply(Pending? p, Type reply)
    {
        lock (_gate)
        {
            var slot = PendingSlot(p);
            if (p is null || slot is null || slot.Stage != Phase.Committed || p.Edge.Reply != reply) return null;
            var h = new Handle(p.Session, _generation, p.Edge.To);
            slot.Ticket = null; slot.Owner = h;
            return h;
        }
    }
    public Cancellation CancelOutcome(Pending? p)
    {
        lock (_gate)
        {
            var slot = PendingSlot(p);
            if (p is null || slot is null) return Cancellation.Rejected;
            var outcome = slot.Stage switch
            {
                Phase.Prepared => Cancellation.NotAdmitted,
                Phase.Admitted => Cancellation.OutcomeUnknown,
                Phase.Committed => Cancellation.Committed,
                _ => throw new InvalidOperationException("invalid pending phase")
            };
            _slots.Remove(p.Session);
            return outcome;
        }
    }
    public bool Cancel(Pending? p) => CancelOutcome(p) != Cancellation.Rejected;
    public bool Abort(Handle? h)
    {
        lock (_gate)
        {
            return h is not null && Owned(h) is not null && _slots.Remove(h.Session);
        }
    }
    public bool Complete(Handle? h) => h is not null && h.State == _terminal && Abort(h);
    public bool Restart()
    {
        lock (_gate)
        {
            _slots.Clear();
            if (_retired || _generation >= _limit) { _retired = true; return false; }
            _generation = checked(_generation + 1); _lastSession = 0; return true;
        }
    }
}
