namespace Ores.Net.Runtime;

/// <summary>
/// Runtime-only bounded i64 channel with revocable readiness subscriptions.
/// This is a substrate for future compiler-lowered static select; it is not
/// source Channel&lt;T&gt; support.
/// </summary>
public sealed class SelectableI64Channel
{
    private const int MaxCapacity = 1_048_576;
    private const int MaxWaiterLimit = 4096;

    public enum ReadStatus
    {
        WouldBlock,
        Value,
        Eof
    }

    public readonly struct ReadResult
    {
        internal ReadResult(ReadStatus status, long value = default)
        {
            Status = status;
            Value = value;
        }

        public ReadStatus Status { get; }
        public long Value { get; }
    }

    public enum WriteStatus
    {
        WouldBlock,
        Written,
        Closed
    }

    internal enum WaitKind
    {
        Read,
        Write
    }

    private sealed class Waiter
    {
        public ulong Id;
        public bool Active;
        public Action<Subscription>? Notify;
    }

    // Immutable global lock rank for combination operations. CAS prevents
    // wrapping or reusing a rank even after permanent counter exhaustion.
    private static long _lastRank;
    private static long AllocateRank()
    {
        while (true)
        {
            long prior = System.Threading.Volatile.Read(ref _lastRank);
            if (prior == long.MaxValue) throw new OverflowException("channel lock rank exhausted");
            long next = prior + 1;
            if (System.Threading.Interlocked.CompareExchange(ref _lastRank, next, prior) == prior)
                return next;
        }
    }
    private readonly long _rank = AllocateRank();

    private readonly object _gate = new();
    private readonly long[] _values;
    private readonly Waiter[] _readers;
    private readonly Waiter[] _writers;
    private int _head;
    private int _tail;
    private int _count;
    private ulong _nextWaiterId = 1;
    private Exception? _notificationFailure;
    private bool _closed;

    public SelectableI64Channel(int capacity, int maxWaiters = 64)
    {
        if (capacity <= 0 || capacity > MaxCapacity)
            throw new ArgumentOutOfRangeException(nameof(capacity),
                $"Channel capacity must be in 1..{MaxCapacity}");
        if (maxWaiters <= 0 || maxWaiters > MaxWaiterLimit)
            throw new ArgumentOutOfRangeException(nameof(maxWaiters),
                $"Channel maxWaiters must be in 1..{MaxWaiterLimit}");

        _values = new long[capacity];
        _readers = CreateWaiters(maxWaiters);
        _writers = CreateWaiters(maxWaiters);
    }

    public int Capacity => _values.Length;

    public int Count
    {
        get { lock (_gate) return _count; }
    }

    public bool Closed
    {
        get { lock (_gate) return _closed; }
    }

    public int PendingReaders
    {
        get { lock (_gate) return ActiveCount(_readers); }
    }

    public int PendingWriters
    {
        get { lock (_gate) return ActiveCount(_writers); }
    }

    public Exception? NotificationFailure
    {
        get { lock (_gate) return _notificationFailure; }
    }

    public Subscription SubscribeReadable(Action<Subscription> notify) =>
        Subscribe(WaitKind.Read, notify);

    public Subscription SubscribeWritable(Action<Subscription> notify) =>
        Subscribe(WaitKind.Write, notify);

    public bool Close()
    {
        NotificationBatch? readers = null, writers = null;
        lock (_gate)
        {
            if (_closed) return false;
            if (ActiveCount(_readers) != 0)
            {
                readers = CreateNotificationBatch();
                Capture(_readers, readers);
            }
            if (ActiveCount(_writers) != 0)
            {
                writers = CreateNotificationBatch();
                Capture(_writers, writers);
            }
            _closed = true;
        }
        readers?.Dispatch();
        writers?.Dispatch();
        return true;
    }

    public bool TryCommitRead(
        Subscription subscription,
        out ReadResult result,
        NotificationBatch notifications)
    {
        ArgumentNullException.ThrowIfNull(notifications);
        notifications.RequireEmpty();

        lock (_gate)
        {
            if (!Matches(subscription, WaitKind.Read))
            {
                result = new ReadResult(ReadStatus.WouldBlock);
                return false;
            }

            if (_count == 0)
            {
                if (!_closed)
                {
                    result = new ReadResult(ReadStatus.WouldBlock);
                    return false;
                }
                CloseLocked(_readers[subscription.Index]);
                result = new ReadResult(ReadStatus.Eof);
                return true;
            }

            if (_closed && _count == 1)
                Capture(_readers, notifications);
            else
                Capture(_writers, notifications);

            var value = _values[_head];
            _head = (_head + 1) % _values.Length;
            _count--;
            CloseLocked(_readers[subscription.Index]);
            result = new ReadResult(ReadStatus.Value, value);
            return true;
        }
    }

    public bool TryCommitWrite(
        Subscription subscription,
        long value,
        out WriteStatus result,
        NotificationBatch notifications)
    {
        ArgumentNullException.ThrowIfNull(notifications);
        notifications.RequireEmpty();

        lock (_gate)
        {
            if (!Matches(subscription, WaitKind.Write))
            {
                result = WriteStatus.WouldBlock;
                return false;
            }
            if (_closed)
            {
                CloseLocked(_writers[subscription.Index]);
                result = WriteStatus.Closed;
                return true;
            }
            if (_count == _values.Length)
            {
                result = WriteStatus.WouldBlock;
                return false;
            }

            Capture(_readers, notifications);
            _values[_tail] = value;
            _tail = (_tail + 1) % _values.Length;
            _count++;
            CloseLocked(_writers[subscription.Index]);
            result = WriteStatus.Written;
            return true;
        }
    }

    /// <summary>
    /// Attempt one non-suspending write without installing a waiter.
    /// A full open channel returns WouldBlock; closure always returns Closed,
    /// even if the closed channel still holds buffered values.
    /// This host primitive does not enable guest try writech lowering.
    /// </summary>
    public WriteStatus TryWriteResult(long value)
    {
        NotificationBatch? notifications = null;
        lock (_gate)
        {
            if (_closed) return WriteStatus.Closed;
            if (_count == _values.Length) return WriteStatus.WouldBlock;
            if (ActiveCount(_readers) != 0)
            {
                notifications = CreateNotificationBatch();
                Capture(_readers, notifications);
            }
            _values[_tail] = value;
            _tail = (_tail + 1) % _values.Length;
            _count++;
        }
        notifications?.Dispatch();
        return WriteStatus.Written;
    }

    // Preserve the existing boolean API for host callers.
    public bool TryWrite(long value) =>
        TryWriteResult(value) == WriteStatus.Written;

    /// <summary>
    /// Atomically enqueue a bounded batch in FIFO order, or enqueue nothing.
    /// This is a NativeAOT-safe host substrate, not guest Channel&lt;T&gt; lowering.
    /// Empty batches succeed only while the channel is open.
    /// </summary>
    public WriteStatus TryWriteBatch(ReadOnlySpan<long> values)
    {
        NotificationBatch? notifications = null;
        lock (_gate)
        {
            if (_closed) return WriteStatus.Closed;
            // Subtraction avoids overflow and rejects oversized batches,
            // even when values.Length exceeds total channel capacity.
            if (values.Length > _values.Length - _count)
                return WriteStatus.WouldBlock;
            if (values.IsEmpty) return WriteStatus.Written;

            // Fail/empty paths allocate nothing. With no registered readers
            // successful writes also avoid allocating a callback batch.
            // Any callback allocations happen before mutating the ring.
            if (ActiveCount(_readers) != 0)
            {
                notifications = CreateNotificationBatch();
                Capture(_readers, notifications);
            }
            foreach (var value in values)
            {
                _values[_tail] = value;
                _tail = (_tail + 1) % _values.Length;
            }
            _count += values.Length;
        }
        notifications?.Dispatch();
        return WriteStatus.Written;
    }

    public ReadResult TryReadResult()
    {
        NotificationBatch? notifications = null;
        ReadResult result;
        lock (_gate)
        {
            if (_count == 0)
                return new ReadResult(
                    _closed ? ReadStatus.Eof : ReadStatus.WouldBlock);

            var waiters = _closed && _count == 1 ? _readers : _writers;
            if (ActiveCount(waiters) != 0)
            {
                notifications = CreateNotificationBatch();
                Capture(waiters, notifications);
            }

            var value = _values[_head];
            _head = (_head + 1) % _values.Length;
            _count--;
            result = new ReadResult(ReadStatus.Value, value);
        }
        notifications?.Dispatch();
        return result;
    }

    public enum TransferStatus { Transferred, SourceEof, DestinationClosed, SourceEmpty, DestinationFull }

    /// <summary>
    /// One-shot advisory publication following an atomic buffered transfer.
    /// The trusted caller must publish after leaving its own commit boundary.
    /// Concurrent or reentrant Publish calls cannot dispatch a second time.
    /// </summary>
    public sealed class TransferPublication
    {
        private readonly NotificationBatch? _source;
        private readonly NotificationBatch? _destination;
        private int _published;
        internal TransferPublication(NotificationBatch? source, NotificationBatch? destination)
        {
            _source = source;
            _destination = destination;
        }
        public bool Publish()
        {
            if (Interlocked.Exchange(ref _published, 1) != 0) return false;
            _source?.Dispatch();
            _destination?.Dispatch();
            return true;
        }
    }

    /// <summary>
    /// Atomically move the oldest buffered value between distinct channels.
    /// Never consume on a miss. Source EOF takes precedence over sink closure.
    /// Capture both notification sets and allocate the publication before
    /// mutating either ring. No guest callbacks run under the channel locks.
    /// Host substrate only; does not admit guest pump syntax.
    /// </summary>
    public static TransferStatus TryTransferDeferred(SelectableI64Channel source,
        SelectableI64Channel destination, out TransferPublication? publication)
    {
        ArgumentNullException.ThrowIfNull(source);
        ArgumentNullException.ThrowIfNull(destination);
        if (ReferenceEquals(source, destination))
            throw new ArgumentException("aliased transfer endpoints", nameof(destination));
        publication = null;
        var first = source._rank < destination._rank ? source : destination;
        var second = ReferenceEquals(first, source) ? destination : source;
        lock (first._gate)
        lock (second._gate)
        {
            if (source._closed && source._count == 0) return TransferStatus.SourceEof;
            if (destination._closed) return TransferStatus.DestinationClosed;
            if (source._count == 0) return TransferStatus.SourceEmpty;
            if (destination._count == destination._values.Length) return TransferStatus.DestinationFull;

            NotificationBatch? from = null, to = null;
            var sourceWaiters = source._closed && source._count == 1
                ? source._readers : source._writers;
            if (ActiveCount(sourceWaiters) != 0)
            {
                from = source.CreateNotificationBatch();
                source.Capture(sourceWaiters, from);
            }
            if (ActiveCount(destination._readers) != 0)
            {
                to = destination.CreateNotificationBatch();
                destination.Capture(destination._readers, to);
            }
            var receipt = new TransferPublication(from, to);
            var value = source._values[source._head];
            source._head = (source._head + 1) % source._values.Length;
            source._count--;
            destination._values[destination._tail] = value;
            destination._tail = (destination._tail + 1) % destination._values.Length;
            destination._count++;
            publication = receipt;
            return TransferStatus.Transferred;
        }
    }

    // Trusted, immediate buffered-read combination. Owner-thread confined
    // activation; all channel locks acquired in immutable identity order.
    // No retained waiters, suspension, cross-owner cancellation or guest ABI.
    public sealed class PolicyCombinationProbe
    {
        public enum Kind { Value, Miss, Exhausted, Cancelled }
        public readonly record struct Item(int Index, long Value);
        public readonly record struct Outcome(Kind Status, IReadOnlyList<Item> Values, long NextTick);
        private readonly int _owner;
        private readonly SelectableI64Channel[] _channels;
        private readonly SelectableI64Channel[] _order;
        private readonly int _quorum;
        private readonly ReadyPolicyStateV1 _policy;
        private long _last = -1;
        private int _busy;

        public PolicyCombinationProbe(SelectableI64Channel[] channels, int quorum,
            ReadyPolicyStateV1.Config config, int historyCapacity)
            : this(channels, quorum, config, historyCapacity, false) { }

        internal PolicyCombinationProbe(SelectableI64Channel[] channels, int quorum,
            ReadyPolicyStateV1.Config config, int historyCapacity, bool serializedCarrierMigration)
        {
            _owner = serializedCarrierMigration ? 0 : Environment.CurrentManagedThreadId;
            ArgumentNullException.ThrowIfNull(channels);
            if (channels.Length is < 2 or > 64 || quorum < 1 || quorum > channels.Length)
                throw new ArgumentOutOfRangeException(nameof(quorum));
            _channels = (SelectableI64Channel[])channels.Clone();
            for (int i = 0; i < _channels.Length; i++)
            {
                ArgumentNullException.ThrowIfNull(_channels[i]);
                for (int j = 0; j < i; j++)
                    if (ReferenceEquals(_channels[i], _channels[j]))
                        throw new ArgumentException("aliased combination endpoint", nameof(channels));
            }
            _order = (SelectableI64Channel[])_channels.Clone();
            Array.Sort(_order, static (a,b) => a._rank.CompareTo(b._rank));
            _quorum = quorum;
            _policy = new ReadyPolicyStateV1(config, historyCapacity);
        }

        public Outcome TryRead(long now) => TryReadCore(now, null, null);

        internal Outcome TryReadClaimed(long now, SelectContinuationFence fence,
            SelectContinuationFence.Execution lease) => TryReadCore(now, fence, lease);

        private Outcome TryReadCore(long now, SelectContinuationFence? fence,
            SelectContinuationFence.Execution? lease)
        {
            if ((_owner != 0 && Environment.CurrentManagedThreadId != _owner) ||
                Interlocked.CompareExchange(ref _busy, 1, 0) != 0)
                throw new InvalidOperationException("combination requires serialized owner");
            try
            {
                if (now < 0 || now < _last)
                    throw new ArgumentOutOfRangeException(nameof(now), "invalid or backward clock");
                _last = now;
                var deadline = _policy.NextEligible(now);
                switch (deadline.Kind)
                {
                    case ReadyPolicyStateV1.DeadlineKind.Invalid:
                    case ReadyPolicyStateV1.DeadlineKind.OutOfRange:
                        throw new ArgumentOutOfRangeException(nameof(now), "invalid policy deadline");
                    case ReadyPolicyStateV1.DeadlineKind.Exhausted:
                        return new(Kind.Exhausted, Array.Empty<Item>(), -1);
                    case ReadyPolicyStateV1.DeadlineKind.Future:
                        if (fence is null) return new(Kind.Miss, Array.Empty<Item>(), deadline.Tick);
                        break;
                }
                var held = new bool[_order.Length];
                var items = new Item[_quorum];
                var batches = new NotificationBatch?[_quorum];
                Outcome outcome;
                try
                {
                    for (int i = 0; i < _order.Length; i++)
                        System.Threading.Monitor.Enter(_order[i]._gate, ref held[i]);
                    int count = 0, possible = 0;
                    for (int i = 0; i < _channels.Length; i++)
                    {
                        var c = _channels[i];
                        if (c._count != 0 || !c._closed) possible++;
                        if (c._count != 0 && count < _quorum)
                            items[count++] = new Item(i, c._values[c._head]);
                    }
                    if (possible < _quorum)
                        return new(Kind.Exhausted, Array.Empty<Item>(), -1);
                    if (deadline.Kind == ReadyPolicyStateV1.DeadlineKind.Future)
                        return new(Kind.Miss, Array.Empty<Item>(), deadline.Tick);
                    if (count != _quorum)
                        return new(Kind.Miss, Array.Empty<Item>(), -1);
                    // All allocations and snapshots precede all mutation.
                    for (int k = 0; k < count; k++)
                    {
                        var c = _channels[items[k].Index];
                        var waiters = c._closed && c._count == 1 ? c._readers : c._writers;
                        if (ActiveCount(waiters) == 0) continue;
                        var batch = c.CreateNotificationBatch();
                        c.Capture(waiters, batch);
                        batches[k] = batch;
                    }
                    outcome = new(Kind.Value, Array.AsReadOnly(items), -1);
                    // Private policy, exact clock, no external callbacks.
                    // Charge first while all locks are held; subsequent ring
                    // mutations are bounded, nonallocating and nonthrowing.
                    void Commit()
                    {
                        if (!_policy.TryCommit(now, true))
                            throw new InvalidOperationException("combination policy invariant");
                        foreach (var item in items)
                        {
                            var c = _channels[item.Index];
                            c._head = (c._head + 1) % c._values.Length;
                            c._count--;
                        }
                    }
                    if (fence is null) Commit();
                    else if (!fence.TryCommitClaimed(lease!, Commit))
                        return new(Kind.Cancelled, Array.Empty<Item>(), -1);
                }
                finally
                {
                    for (int i = held.Length - 1; i >= 0; i--)
                        if (held[i]) System.Threading.Monitor.Exit(_order[i]._gate);
                }
                foreach (var batch in batches) batch?.Dispatch();
                return outcome;
            }
            finally { Volatile.Write(ref _busy, 0); }
        }
    }

    public bool TryRead(out long value)
    {
        var result = TryReadResult();
        if (result.Status == ReadStatus.Value)
        {
            value = result.Value;
            return true;
        }
        value = default;
        return false;
    }

    public NotificationBatch CreateNotificationBatch() =>
        new(this, _readers.Length);

    private Subscription Subscribe(
        WaitKind kind,
        Action<Subscription> notify)
    {
        ArgumentNullException.ThrowIfNull(notify);

        Subscription subscription;
        Action<Subscription>? immediate = null;
        lock (_gate)
        {
            var waiters = kind == WaitKind.Read ? _readers : _writers;
            var index = FindEmpty(waiters);
            if (index < 0)
                throw new InvalidOperationException(
                    "Channel select waiter capacity exhausted");
            if (_nextWaiterId == ulong.MaxValue)
                throw new OverflowException(
                    "Channel select waiter identity exhausted");

            var id = _nextWaiterId++;
            subscription = new Subscription(this, kind, index, id);
            var waiter = waiters[index];
            waiter.Id = id;
            waiter.Active = true;
            waiter.Notify = notify;

            var ready = kind == WaitKind.Read
                ? _count != 0 || _closed
                : _count != _values.Length || _closed;
            if (ready) immediate = notify;
        }

        if (immediate is not null)
        {
            try
            {
                immediate(subscription);
            }
            catch
            {
                _ = subscription.Close();
                throw;
            }
        }
        return subscription;
    }

    private void Capture(Waiter[] waiters, NotificationBatch notifications)
    {
        notifications.Attach(this);
        var kind = ReferenceEquals(waiters, _readers)
            ? WaitKind.Read : WaitKind.Write;
        for (var index = 0; index < waiters.Length; index++)
        {
            var waiter = waiters[index];
            if (!waiter.Active || waiter.Notify is null) continue;
            notifications.Add(waiter.Notify,
                new Subscription(this, kind, index, waiter.Id));
        }
        notifications.SortByAge();
    }

    private bool Matches(Subscription subscription, WaitKind expected)
    {
        if (!ReferenceEquals(subscription.Owner, this) ||
            subscription.Kind != expected)
            return false;

        var waiters = expected == WaitKind.Read ? _readers : _writers;
        if ((uint)subscription.Index >= (uint)waiters.Length) return false;
        var waiter = waiters[subscription.Index];
        return waiter.Active && waiter.Id == subscription.Id;
    }

    private bool Close(Subscription subscription)
    {
        lock (_gate)
        {
            if (!ReferenceEquals(subscription.Owner, this)) return false;
            var waiters = subscription.Kind == WaitKind.Read
                ? _readers : _writers;
            if ((uint)subscription.Index >= (uint)waiters.Length)
                return false;
            var waiter = waiters[subscription.Index];
            if (!waiter.Active || waiter.Id != subscription.Id)
                return false;
            CloseLocked(waiter);
            return true;
        }
    }

    private static void CloseLocked(Waiter waiter)
    {
        waiter.Active = false;
        waiter.Notify = null;
    }

    private static int FindEmpty(Waiter[] waiters)
    {
        for (var i = 0; i < waiters.Length; i++)
            if (!waiters[i].Active) return i;
        return -1;
    }

    private static int ActiveCount(Waiter[] waiters)
    {
        var count = 0;
        foreach (var waiter in waiters)
            if (waiter.Active) count++;
        return count;
    }

    private static Waiter[] CreateWaiters(int count)
    {
        var waiters = new Waiter[count];
        for (var i = 0; i < count; i++)
            waiters[i] = new Waiter();
        return waiters;
    }

    private void RecordNotificationFailure(Exception error)
    {
        lock (_gate)
            _notificationFailure ??= error;
    }

    public sealed class Subscription
    {
        private readonly SelectableI64Channel _owner;
        private readonly WaitKind _kind;
        private readonly int _index;
        private readonly ulong _id;

        internal Subscription(
            SelectableI64Channel owner,
            WaitKind kind,
            int index,
            ulong id)
        {
            _owner = owner;
            _kind = kind;
            _index = index;
            _id = id;
        }

        internal SelectableI64Channel Owner => _owner;
        internal WaitKind Kind => _kind;
        internal int Index => _index;
        internal ulong Id => _id;

        public bool Active
        {
            get
            {
                lock (_owner._gate)
                    return _owner.Matches(this, _kind);
            }
        }

        public bool Close() => _owner.Close(this);
    }

    /// <summary>
    /// Preallocated callback batch. Capture happens before channel mutation;
    /// dispatch happens after select/channel locks are released.
    /// </summary>
    public sealed class NotificationBatch
    {
        private readonly Action<Subscription>?[] _callbacks;
        private readonly Subscription?[] _subscriptions;
        private SelectableI64Channel? _owner;
        private int _count;

        internal NotificationBatch(SelectableI64Channel owner, int capacity)
        {
            _owner = owner;
            _callbacks = new Action<Subscription>?[capacity];
            _subscriptions = new Subscription?[capacity];
        }

        public int Count => _count;

        // Recycled waiter slots do not encode registration order. Keep the
        // callback and subscription arrays paired while sorting by identity.
        private static readonly System.Collections.Generic.Comparer<Subscription?> AgeComparer =
            System.Collections.Generic.Comparer<Subscription?>.Create(
                (left, right) => left!.Id.CompareTo(right!.Id));

        internal void SortByAge()
        {
            if (_count > 1)
                Array.Sort(_subscriptions, _callbacks, 0, _count, AgeComparer);
        }


        internal void RequireEmpty()
        {
            if (_count != 0)
                throw new InvalidOperationException(
                    "Channel notification batch must be empty");
        }

        internal void Attach(SelectableI64Channel owner)
        {
            if (!ReferenceEquals(_owner, owner))
                throw new InvalidOperationException(
                    "Notification batch belongs to another channel");
        }

        internal void Add(
            Action<Subscription> callback,
            Subscription subscription)
        {
            if (_count == _callbacks.Length)
                throw new InvalidOperationException(
                    "Channel notification batch overflow");
            _callbacks[_count] = callback;
            _subscriptions[_count] = subscription;
            _count++;
        }

        public void Dispatch()
        {
            Exception? first = null;
            for (var i = 0; i < _count; i++)
            {
                var callback = _callbacks[i];
                var subscription = _subscriptions[i];
                _callbacks[i] = null;
                _subscriptions[i] = null;
                try
                {
                    if (callback is not null && subscription is not null)
                        callback(subscription);
                }
                catch (Exception error)
                {
                    first ??= error;
                }
            }
            _count = 0;
            if (first is not null) _owner?.RecordNotificationFailure(first);
        }
    }
}
