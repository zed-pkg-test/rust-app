namespace Ores.Net.Runtime;

/// Bounded host policy substrate. Caller must serialize this object with the
/// authoritative endpoint commit. Not guest lowering or timer registration.
public sealed class ReadyPolicyStateV1
{
    public readonly record struct Config(long Rate, long Period, long Burst, long Cooldown, long Limit);
    public enum DeadlineKind { Ready, Future, Exhausted, OutOfRange, Invalid }
    public readonly record struct Deadline(DeadlineKind Kind, long Tick);
    private readonly Config _cfg;
    private readonly long[] _history;
    private int _head, _size;
    private long _credit, _last, _count;
    private bool _committed;

    public ReadyPolicyStateV1(Config cfg, int capacity)
    {
        if (capacity is < 1 or > 1_000_000 || cfg.Rate < 0 || cfg.Rate > capacity ||
            cfg.Period < 0 || cfg.Burst < 0 || cfg.Cooldown < 0 || cfg.Limit < 0 ||
            (cfg.Rate == 0 ? cfg.Period != 0 || cfg.Burst != 0 :
                cfg.Period == 0 || cfg.Burst > cfg.Rate || cfg.Burst > long.MaxValue / cfg.Period))
            throw new ArgumentOutOfRangeException(nameof(cfg), "invalid bounded Ready policy");
        _cfg = cfg;
        _history = new long[capacity];
        _credit = checked(cfg.Burst * cfg.Period);
    }
    private int Expired(long now)
    {
        int n = 0;
        while (n < _size && now - _history[(_head + n) % _history.Length] >= _cfg.Period) n++;
        return n;
    }
    private long Available(long now)
    {
        if (_cfg.Burst == 0) return 0;
        long cap = checked(_cfg.Burst * _cfg.Period);
        long gap = cap - _credit;
        long threshold = gap / _cfg.Rate + (gap % _cfg.Rate == 0 ? 0 : 1);
        long delta = now - _last;
        return delta >= threshold ? cap : checked(_credit + _cfg.Rate * delta);
    }
    /// Advisory only: assumes fixed policy state and no intervening commits.
    public Deadline NextEligible(long now)
    {
        if (now < 0 || (_committed && now < _last)) return new(DeadlineKind.Invalid, 0);
        if (_cfg.Limit != 0 && _count >= _cfg.Limit) return new(DeadlineKind.Exhausted, 0);
        long delay = 0;
        if (_committed) delay = Math.Max(delay, _cfg.Cooldown - (now - _last));
        if (_cfg.Rate != 0 && _size - Expired(now) >= _cfg.Rate)
            delay = Math.Max(delay, _cfg.Period - (now - _history[_head]));
        if (_cfg.Burst != 0)
        {
            long missing = _cfg.Period - Available(now);
            if (missing > 0)
                delay = Math.Max(delay, missing / _cfg.Rate + (missing % _cfg.Rate == 0 ? 0 : 1));
        }
        if (delay > long.MaxValue - now) return new(DeadlineKind.OutOfRange, 0);
        return new(delay == 0 ? DeadlineKind.Ready : DeadlineKind.Future, checked(now + delay));
    }
    /// Must be invoked at the already-authorized endpoint commit boundary.
    public bool TryCommit(long now, bool authorized)
    {
        if (!authorized || NextEligible(now).Kind != DeadlineKind.Ready) return false;
        if (_cfg.Rate != 0)
        {
            int n = Expired(now);
            _head = (_head + n) % _history.Length;
            _size -= n;
            _history[(_head + _size) % _history.Length] = now;
            _size++;
        }
        if (_cfg.Burst != 0) _credit = Available(now) - _cfg.Period;
        if (_cfg.Limit != 0) _count = checked(_count + 1);
        _last = now;
        _committed = true;
        return true;
    }
}
