// Independent bounded host oracle, not production compiler/guest parity.
using System.Globalization;
using System.Security.Cryptography;
using System.Text;

internal static class Program
{
    private static readonly int[] Parent = {0,0,0,1,2,4}, Nodes={0,3,5};
    private static readonly long[,] Cap={{3,3},{2,2},{3,3},{2,2},{2,3},{3,3}}, Q={{2,1},{1,2}};
    private readonly record struct Handle(int Owner, long Gen);
    private readonly record struct Slot(int Node, long Gen);
    private static void Require(bool ok){if(!ok)throw new InvalidOperationException("accounting invariant");}
    private static long[,] Charges(Slot[] slots)
    {
        var used=new long[6,2];
        for(int o=0;o<slots.Length;o++)
        {
            int n=slots[o].Node;
            if(n<0)continue;
            while(true)
            {
                for(int p=0;p<2;p++)used[n,p]=checked(used[n,p]+Q[o,p]);
                if(n==0)break;
                n=Parent[n];
            }
        }
        return used;
    }
    private static bool Fits(long[,] used)
    {
        for(int n=0;n<6;n++)for(int p=0;p<2;p++)
            if(used[n,p]<0||used[n,p]>Cap[n,p])return false;
        return true;
    }
    private static bool Equal(long[,] a,long[,] b)
    {
        for(int n=0;n<6;n++)for(int p=0;p<2;p++)if(a[n,p]!=b[n,p])return false;
        return true;
    }
    private static bool Valid(Slot[] s,Handle h)=>s[h.Owner].Node>=0&&s[h.Owner].Gen==h.Gen;
    private static Handle? Replace(Slot[] s,int owner,int node)
    {
        if(s[owner].Gen==long.MaxValue)return null;
        var gen=s[owner].Gen+1;
        var next=(Slot[])s.Clone();next[owner]=new Slot(node,gen);
        if(!Fits(Charges(next)))return null;
        s[owner]=next[owner];return new Handle(owner,gen);
    }
    private static Handle? Reserve(Slot[] s,int o,int n)=>s[o].Node<0?Replace(s,o,n):null;
    private static Handle? Transfer(Slot[] s,Handle h,int n)=>Valid(s,h)&&s[h.Owner].Node!=n?Replace(s,h.Owner,n):null;
    private static bool Retire(Slot[] s,Handle h)=>Valid(s,h)&&Replace(s,h.Owner,-1).HasValue;
    private static void Main()
    {
        CultureInfo.CurrentCulture=CultureInfo.InvariantCulture;
        using var hash=IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
        const int radix=18,histories=radix*radix*radix*radix;
        int accepted=0,denied=0;
        var row=new StringBuilder(160);
        for(int history=0;history<histories;history++)
        {
            Slot[] slots={new(-1,0),new(-1,0)};
            var live=new Handle?[2];var old=new Handle?[2];
            int code=history;row.Clear();row.Append(history);
            for(int step=0;step<4;step++)
            {
                int a=code%radix;code/=radix;
                int owner=a%2,op=a/2;
                var before=Charges(slots);bool ok=false;
                if(op<3&&live[owner] is null){live[owner]=Reserve(slots,owner,Nodes[op]);ok=live[owner].HasValue;}
                else if(op>=3&&op<6&&live[owner] is Handle h)
                {
                    var next=Transfer(slots,h,Nodes[op-3]);
                    if(next.HasValue){old[owner]=h;live[owner]=next;ok=true;}
                }
                else if(op==6&&live[owner] is Handle retiring)
                {
                    Require(Retire(slots,retiring));old[owner]=retiring;live[owner]=null;ok=true;
                }
                else if(op==7&&old[owner] is Handle stale)Require(!Retire(slots,stale));
                else if(op==8&&old[owner] is Handle stale2)Require(!Transfer(slots,stale2,5).HasValue);
                var after=Charges(slots);
                if(ok)accepted++;else{denied++;Require(Equal(before,after));}
                row.Append('\t').Append(ok?1:0);
                for(int n=0;n<6;n++)for(int p=0;p<2;p++)row.Append(',').Append(after[n,p]);
            }
            foreach(var h in live)if(h.HasValue)Require(Retire(slots,h.Value));
            Require(Equal(Charges(slots),new long[6,2]));
            row.Append('\n');hash.AppendData(Encoding.UTF8.GetBytes(row.ToString()));
        }
        string digest=Convert.ToHexString(hash.GetHashAndReset()).ToLowerInvariant();
        Require(accepted==133524&&denied==286380);
        Require(digest=="15b567505ebbe820d9af35bdb71ec495b41fd3f7c45cf8ed00f1bb846fbca913");
        Console.WriteLine($"CBC_TREE_PARITY_PASS histories={histories} operations={histories*4} accepted={accepted} denied={denied} sha256={digest}");
    }
}
