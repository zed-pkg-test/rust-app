// Linux NativeAOT host witness using OpenSSL 3 Ed25519. No managed JIT fallback.
using System.Buffers.Binary;
using System.Runtime.InteropServices;
using System.Text;

internal static partial class SignedPrepare
{
    [LibraryImport("libcrypto.so.3", StringMarshalling=StringMarshalling.Utf8)]
    private static partial nint EVP_PKEY_new_raw_public_key_ex(nint ctx,string name,nint props,byte[] key,nuint len);
    [LibraryImport("libcrypto.so.3")] private static partial nint EVP_MD_CTX_new();
    [LibraryImport("libcrypto.so.3")] private static partial void EVP_MD_CTX_free(nint ctx);
    [LibraryImport("libcrypto.so.3")] private static partial void EVP_PKEY_free(nint key);
    [LibraryImport("libcrypto.so.3")] private static partial int EVP_DigestVerifyInit(nint ctx,nint pctx,nint md,nint engine,nint key);
    [LibraryImport("libcrypto.so.3")] private static partial int EVP_DigestVerify(nint ctx,byte[] sig,nuint slen,byte[] msg,nuint mlen);
    private static byte[] Fill(int n,byte b)=>Enumerable.Repeat(b,n).ToArray();
    private static void Require(bool b){if(!b)throw new InvalidOperationException("signed prepare");}
    private static byte[] Message(byte[] h,Part p){
        byte[] e=new byte[8];BinaryPrimitives.WriteUInt64BigEndian(e,p.Epoch);
        return [..Encoding.ASCII.GetBytes("atto-tx-prepare-receipt-v1\0"),..h,..p.Id,..e,..p.Intent];
    }
    private static bool Verify(byte[] pk,byte[] m,byte[] s){
        if(pk.Length!=32||s.Length!=64)return false;
        nint key=EVP_PKEY_new_raw_public_key_ex(0,"ED25519",0,pk,32),ctx=0;
        try{if(key==0)return false;ctx=EVP_MD_CTX_new();
            return ctx!=0&&EVP_DigestVerifyInit(ctx,0,0,0,key)==1&&EVP_DigestVerify(ctx,s,64,m,(nuint)m.Length)==1;
        }finally{if(ctx!=0)EVP_MD_CTX_free(ctx);if(key!=0)EVP_PKEY_free(key);}
    }
    private sealed record Receipt(Prepared Evidence,byte[] Signature);
    private static (string Id,ulong Epoch) Identity(Part p)=>(Convert.ToHexString(p.Id),p.Epoch);
    private static bool Admit(byte[] h,Part[] p,Receipt[] rs,Dictionary<(string Id,ulong Epoch),byte[]> keys){
        if(keys.Count!=p.Length||!p.All(part=>keys.ContainsKey(Identity(part))))return false;
        if(keys.Values.Any(k=>k.Length!=32)||keys.Values.Select(k=>Convert.ToHexString(k)).Distinct().Count()!=keys.Count)return false;
        if(!Binding.Complete(h,p,rs.Select(r=>r.Evidence).ToArray()))return false;
        return rs.All(r=>keys.TryGetValue(Identity(r.Evidence.Participant),out var k)&&Verify(k,Message(h,r.Evidence.Participant),r.Signature));
    }
    internal static void Run(){
        Part[] p=[new(Fill(16,1),1,Fill(32,11)),new(Fill(16,2),9007199254740993UL,Fill(32,12)),new(Fill(16,3),ulong.MaxValue,Fill(32,13))];
        byte[] h=Binding.Plan(Fill(16,1),Fill(16,2),Fill(16,3),p);
        string[] pubs=["8a88e3dd7409f195fd52db2d3cba5d72ca6709bf1d94121bf3748801b40f6f5c","8139770ea87d175f56a35466c34c7ecccb8d8a91b4ee37a25df60f5b8fc9b394","ed4928c628d1c2c6eae90338905995612959273a5c63f93636c14614ac8737d1"];
        string[] sigs=["7753074777750a67751bd2d8a70e20a3bf19a2ea2f8147e10387ffadc89952e1f7cdca373142445573a883b0e5093b15f583dbeb5899bfbf19383d5fc3d9fc05","21d98602258ccc8f3c9b3ce16767d4f36bdf3473d5b233c69c4982b81cf44d5ad6df7adefdd48b87eea90ca9ea6daaccf280875d8e551d8eba84c52c60f8810d","a94184fcb3cda40355d35d8aab1c8f1d0b4d3a7afe2e460fcd7f2abbbb3c68ed52fbe8cc352d0258bd28746201651f68a987a1d9e3a60c0acac9dd306bf98e04"];
        var keys=new Dictionary<(string Id,ulong Epoch),byte[]>();Receipt[] rs=new Receipt[3];
        for(int i=0;i<3;i++){keys.Add(Identity(p[i]),Convert.FromHexString(pubs[i]));rs[i]=new(new(h,p[i]),Convert.FromHexString(sigs[i]));}
        for(int m=0;m<8;m++)Require(Admit(h,p,rs.Where((_,i)=>(m&(1<<i))!=0).ToArray(),keys)==(m==7));
        Require(Admit(h,p,rs.Reverse().ToArray(),keys));
        for(int bit=0;bit<512;bit++){var bad=(Receipt[])rs.Clone();byte[] s=(byte[])rs[1].Signature.Clone();s[bit/8]^=(byte)(1<<(bit%8));bad[1]=new(rs[1].Evidence,s);Require(!Admit(h,p,bad,keys));}
        byte[] foreign=Binding.Plan(Fill(16,1),Fill(16,2),Fill(16,4),p);
        Require(!Admit(foreign,p,rs.Select((r,i)=>new Receipt(new(foreign,p[i]),r.Signature)).ToArray(),keys));
        Require(!Admit(h,p,[rs[0],rs[0],rs[2]],keys));
        Require(!Admit(h,p,[rs[0],new(rs[1].Evidence,new byte[63]),rs[2]],keys));
        var newerOnly=new Dictionary<(string Id,ulong Epoch),byte[]>(keys);
        var historical=newerOnly[Identity(p[1])];newerOnly.Remove(Identity(p[1]));
        newerOnly.Add((Identity(p[1]).Id,p[1].Epoch+1),historical);
        Require(!Admit(h,p,rs,newerOnly)); // signatures remain valid, enrollment is wrong
        var extra=new Dictionary<(string Id,ulong Epoch),byte[]>(keys);
        extra.Add((Identity(p[1]).Id,p[1].Epoch+1),historical);
        Require(!Admit(h,p,rs,extra));
        keys[Identity(p[1])]=keys[Identity(p[0])];Require(!Admit(h,p,rs,keys));
        keys.Remove(Identity(p[1]));Require(!Admit(h,p,rs,keys));
        Console.WriteLine("NET_EXACT_ENROLLMENT_PASS historical_epoch=1 extra_key=1 alias=1 guest_atto=0");
        Console.WriteLine("NET_SIGNED_PREPARE_PASS goldens=3 subsets=8 bitflips=512 guest_atto=0");
    }
}
