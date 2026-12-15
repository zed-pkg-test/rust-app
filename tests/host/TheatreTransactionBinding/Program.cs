// Candidate transaction identity and prepare-set witness. HOST_ONLY.
// A receipt must be authenticated and durable by the trusted provider before
// calling this code. This is not consensus, a network API or an Atto guest.
using System.Buffers.Binary;
using System.Security.Cryptography;
using System.Text;

internal sealed class Part
{
    private readonly byte[] id;
    private readonly byte[] intent;
    internal ulong Epoch { get; }
    internal ReadOnlySpan<byte> Id => id;
    internal ReadOnlySpan<byte> Intent => intent;
    internal Part(byte[] id, ulong epoch, byte[] intent)
    {
        if (!Binding.ValidId(id) || epoch == 0 || intent is null || intent.Length != 32)
            throw new ArgumentException("participant");
        this.id = (byte[])id.Clone();
        this.intent = (byte[])intent.Clone();
        Epoch = epoch;
    }
}
internal sealed class Prepared
{
    private readonly byte[] plan;
    internal ReadOnlySpan<byte> Plan => plan;
    internal Part Participant { get; }
    internal Prepared(byte[] plan, Part participant)
    {
        if (plan is null || plan.Length != 32 || participant is null)
            throw new ArgumentException("receipt");
        this.plan = (byte[])plan.Clone();
        Participant = participant;
    }
}
internal static class Binding
{
    internal static bool ValidId(byte[]? id) =>
        id is { Length: 16 } && id.Any(x => x != 0);

    private static Part[] Canonical(IReadOnlyList<Part> input)
    {
        if (input is null || input.Count is < 1 or > 32)
            throw new ArgumentException("participant count");
        Part[] copy = input.ToArray();
        if (copy.Any(p => p is null)) throw new ArgumentException("participant");
        Array.Sort(copy, (x, y) => x.Id.SequenceCompareTo(y.Id));
        for (int i = 1; i < copy.Length; i++)
            if (copy[i - 1].Id.SequenceEqual(copy[i].Id))
                throw new ArgumentException("duplicate participant");
        return copy;
    }

    internal static byte[] Plan(byte[] domain, byte[] tenant, byte[] transaction, IReadOnlyList<Part> parts)
    {
        if (!ValidId(domain) || !ValidId(tenant) || !ValidId(transaction))
            throw new ArgumentException("scope");
        Part[] ordered = Canonical(parts);
        using IncrementalHash h = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
        h.AppendData(Encoding.ASCII.GetBytes("atto-tx-plan-v1\0"));
        h.AppendData(domain); h.AppendData(tenant); h.AppendData(transaction);
        h.AppendData(new[] { (byte)ordered.Length });
        Span<byte> epoch = stackalloc byte[8];
        foreach (Part p in ordered)
        {
            h.AppendData(p.Id);
            BinaryPrimitives.WriteUInt64BigEndian(epoch, p.Epoch);
            h.AppendData(epoch);
            h.AppendData(p.Intent);
        }
        return h.GetHashAndReset();
    }

    internal static byte[] Decision(byte[] digest, bool commit)
    {
        if (digest is null || digest.Length != 32) throw new ArgumentException("digest");
        using IncrementalHash h = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
        h.AppendData(Encoding.ASCII.GetBytes("atto-tx-decision-v1\0"));
        h.AppendData(digest);
        h.AppendData(new[] { (byte)(commit ? 1 : 2) });
        return h.GetHashAndReset();
    }

    internal static bool Complete(byte[] digest, IReadOnlyList<Part> expected, IReadOnlyList<Prepared> receipts)
    {
        if (digest is null || digest.Length != 32 || expected is null || receipts is null ||
            expected.Count != receipts.Count || expected.Count is < 1 or > 32) return false;
        try
        {
            Part[] provided = new Part[receipts.Count];
            for (int i = 0; i < receipts.Count; i++)
            {
                Prepared receipt = receipts[i];
                if (receipt is null || !receipt.Plan.SequenceEqual(digest)) return false;
                provided[i] = receipt.Participant;
            }
            Part[] a = Canonical(expected), b = Canonical(provided);
            for (int i = 0; i < a.Length; i++)
                if (!a[i].Id.SequenceEqual(b[i].Id) || a[i].Epoch != b[i].Epoch ||
                    !a[i].Intent.SequenceEqual(b[i].Intent)) return false;
            return true;
        }
        catch (ArgumentException) { return false; }
    }
}
internal static class Program
{
    private static byte[] Fill(int n, byte v) => Enumerable.Repeat(v, n).ToArray();
    private static void Require(bool yes) { if (!yes) throw new InvalidOperationException("transaction binding"); }
    private static void Reject(Action f)
    {
        try { f(); } catch (ArgumentException) { return; }
        throw new InvalidOperationException("accepted invalid input");
    }
    private static Prepared[] Receipts(byte[] digest, IReadOnlyList<Part> parts) =>
        parts.Select(p => new Prepared(digest, p)).ToArray();

    public static void Main()
    {
        SignedPrepare.Run();
        DurableVoter.Run();
        byte[] d = Fill(16, 1), t = Fill(16, 2), x = Fill(16, 3);
        Part[] p = [new(Fill(16,1),1,Fill(32,11)), new(Fill(16,2),(1UL<<53)+1,Fill(32,12)),
                    new(Fill(16,3),ulong.MaxValue,Fill(32,13))];
        byte[] h = Binding.Plan(d,t,x,p);
        string hex = Convert.ToHexString(h).ToLowerInvariant();
        Require(hex == "a9dc0d8a7463981817c6c1a8a82dd9c0f3640c02d3ab33fe6aa8c83f6534ecb2");
        Require(Convert.ToHexString(Binding.Decision(h,true)).ToLowerInvariant() ==
                "6be96314ee73f01db5dab9a80ce3e01fda51d1866e7591f4a07eb530a3adfd1d");
        Require(Convert.ToHexString(Binding.Decision(h,false)).ToLowerInvariant() ==
                "99ba34bb2057b86135ec71e402405495134979933f0ff6628e53b914c358fca2");
        Part[] five = [..p, new(Fill(16,4),1UL<<63,Fill(32,14)), new(Fill(16,5),2,Fill(32,15))];
        int checks = 0;
        foreach (Part[] parts in new[] { p, five })
        {
            byte[] digest = Binding.Plan(d,t,x,parts);
            Require(Binding.Plan(d,t,x,parts.Reverse().ToArray()).SequenceEqual(digest));
            for (int mask = 0; mask < (1 << parts.Length); mask++)
            {
                Part[] subset = parts.Where((_,i)=>(mask & (1<<i)) != 0).ToArray();
                Require(Binding.Complete(digest,parts,Receipts(digest,subset)) == (subset.Length == parts.Length));
                checks++;
            }
        }
        byte[] foreign=Binding.Plan(d,t,Fill(16,4),p);
        Require(!Binding.Complete(h,p,Receipts(foreign,p)));
        Require(!Binding.Complete(h,p,Receipts(h,[p[0],p[0],p[2]])));
        Require(!Binding.Complete(h,p,Receipts(h,[p[0],new(Fill(16,2),1UL<<53,Fill(32,12)),p[2]])));
        Require(!Binding.Complete(h,p,Receipts(h,[p[0],p[1],new(Fill(16,3),ulong.MaxValue,Fill(32,14))])));
        Require(!Binding.Plan(Fill(16,4),t,x,p).SequenceEqual(h));
        Require(!Binding.Plan(d,Fill(16,4),x,p).SequenceEqual(h));
        Reject(()=>Binding.Plan(d,t,x,[]));
        Reject(()=>Binding.Plan(d,t,x,[p[0],p[0]]));
        Reject(()=>new Part(Fill(16,1),0,Fill(32,1)));
        Reject(()=>Binding.Plan(new byte[16],t,x,p));
        byte[] mutableId=Fill(16,1), mutableIntent=Fill(32,11);
        Part copied=new(mutableId,1,mutableIntent);
        mutableId[0]=9;mutableIntent[0]=9;
        Require(Binding.Plan(d,t,x,[copied,p[1],p[2]]).SequenceEqual(h));
        byte[] mutableDigest=(byte[])h.Clone();
        var receipt=new Prepared(mutableDigest,p[0]);mutableDigest[0]^=1;
        Require(Binding.Complete(h,p,[receipt,new(h,p[1]),new(h,p[2])]));
        Console.WriteLine($"THEATRE_TX_BINDING_HOST_PASS {hex} prepare_subsets={checks} guest_atto=0");
    }
}
