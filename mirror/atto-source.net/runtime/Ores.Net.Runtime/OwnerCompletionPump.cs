using System;
using System.Diagnostics;
using System.Threading;

namespace Ores.Net.Runtime;

// Trusted host reference, not wired into ActorDispatchDomains or guest entry.
// Fixed storage and O(1) slot bookkeeping. Monitor may block; not hard RT.
internal sealed class OwnerCompletionPump
{
    internal enum Outcome { Ran, Timeout, Drained, Foreign, Busy }
    internal readonly struct Ticket
    {
        internal readonly object? Identity;
        internal readonly int Slot;
        internal readonly ulong Generation;
        internal Ticket(object identity,int slot,ulong generation)
        { Identity=identity; Slot=slot; Generation=generation; }
    }
    private enum Phase : byte { Free, Reserved, Ready, Running }
    private struct Slot
    {
        internal Phase Phase;
        internal ulong Generation, Value;
    }
    private readonly object _identity = new();
    private readonly object _gate = new();
    // Retain the actual managed thread object, not a numeric thread id.
    private readonly Thread _owner = Thread.CurrentThread;
    private readonly Slot[] _slots;
    private readonly int[] _free, _ready;
    private readonly ulong _generationLimit;
    private int _freeCount, _head, _tail, _queued, _live;
    private bool _sealed, _active;

    internal OwnerCompletionPump(int capacity,ulong generationLimit=ulong.MaxValue)
    {
        if(capacity<1 || capacity>65536) throw new ArgumentOutOfRangeException(nameof(capacity));
        if(generationLimit==0) throw new ArgumentOutOfRangeException(nameof(generationLimit));
        _generationLimit=generationLimit;
        _slots=new Slot[capacity]; _free=new int[capacity]; _ready=new int[capacity];
        _freeCount=capacity;
        for(int i=0;i<capacity;i++) _free[i]=capacity-1-i;
    }
    private int Advance(int i) => i+1==_slots.Length ? 0 : i+1;
    private bool Valid(Ticket t) => ReferenceEquals(t.Identity,_identity)
        && (uint)t.Slot<(uint)_slots.Length && t.Generation!=0
        && _slots[t.Slot].Generation==t.Generation;
    private void Release(int i)
    {
        ref Slot s=ref _slots[i];
        s.Phase=Phase.Free; s.Value=0; --_live;
        if(s.Generation<_generationLimit) _free[_freeCount++]=i;
    }
    // The value-type ticket does not allocate a per-reservation object.
    // Trusted host metadata, not a cryptographic capability.
    internal bool TryReserve(out Ticket ticket)
    {
        lock(_gate)
        {
            ticket=default;
            if(_sealed||_freeCount==0) return false;
            int i=_free[--_freeCount];
            ref Slot s=ref _slots[i];
            ++s.Generation; s.Phase=Phase.Reserved; ++_live;
            ticket=new Ticket(_identity,i,s.Generation);
            return true;
        }
    }
    internal bool Complete(Ticket ticket,ulong value)
    {
        lock(_gate)
        {
            if(!Valid(ticket)||_slots[ticket.Slot].Phase!=Phase.Reserved)return false;
            ref Slot s=ref _slots[ticket.Slot];
            s.Value=value;s.Phase=Phase.Ready;
            _ready[_tail]=ticket.Slot;_tail=Advance(_tail);++_queued;
            Monitor.Pulse(_gate);return true;
        }
    }
    internal bool Cancel(Ticket ticket)
    {
        lock(_gate)
        {
            if(!Valid(ticket)||_slots[ticket.Slot].Phase!=Phase.Reserved)return false;
            Release(ticket.Slot);Monitor.Pulse(_gate);return true;
        }
    }
    internal void Seal()
    {
        lock(_gate){_sealed=true;Monitor.Pulse(_gate);}
    }
    internal bool CanDispatchHere()
    {
        if(!ReferenceEquals(Thread.CurrentThread,_owner))return false;
        lock(_gate)return !_active;
    }
    internal Outcome RunOne(int timeoutMilliseconds,Action<ulong> consume)
    {
        if(!ReferenceEquals(Thread.CurrentThread,_owner))return Outcome.Foreign;
        if(timeoutMilliseconds<0)throw new ArgumentOutOfRangeException(nameof(timeoutMilliseconds));
        ArgumentNullException.ThrowIfNull(consume);
        int i;ulong value;
        lock(_gate)
        {
            if(_active)return Outcome.Busy;
            long start=Stopwatch.GetTimestamp();
            while(_queued==0 && !(_sealed&&_live==0))
            {
                double left=timeoutMilliseconds-Stopwatch.GetElapsedTime(start).TotalMilliseconds;
                if(left<=0)return Outcome.Timeout;
                // Recheck the predicate after every wake, including timeout.
                Monitor.Wait(_gate,(int)Math.Ceiling(left));
            }
            if(_queued==0)return Outcome.Drained;
            i=_ready[_head];_head=Advance(_head);--_queued;
            value=_slots[i].Value;_slots[i].Phase=Phase.Running;_active=true;
        }
        try{consume(value);return Outcome.Ran;}
        finally
        {
            lock(_gate){Release(i);_active=false;Monitor.Pulse(_gate);}
        }
    }
}
