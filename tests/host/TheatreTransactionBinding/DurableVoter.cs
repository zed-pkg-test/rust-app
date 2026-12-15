// Linux NativeAOT fixed-roster host voter reference; not Raft or guest code.
using System.Buffers.Binary;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
internal static partial class DurableVoter
{
    [LibraryImport("libcrypto.so.3",StringMarshalling=StringMarshalling.Utf8)] private static partial nint EVP_PKEY_new_raw_private_key_ex(nint c,string n,nint p,byte[] k,nuint l);
    [LibraryImport("libcrypto.so.3",StringMarshalling=StringMarshalling.Utf8)] private static partial nint EVP_PKEY_new_raw_public_key_ex(nint c,string n,nint p,byte[] k,nuint l);
    [LibraryImport("libcrypto.so.3")] private static partial int EVP_PKEY_get_raw_public_key(nint k,[Out] byte[] b,ref nuint n);
    [LibraryImport("libcrypto.so.3")] private static partial void EVP_PKEY_free(nint k);
    [LibraryImport("libcrypto.so.3")] private static partial nint EVP_MD_CTX_new();
    [LibraryImport("libcrypto.so.3")] private static partial void EVP_MD_CTX_free(nint c);
    [LibraryImport("libcrypto.so.3")] private static partial int EVP_DigestSignInit(nint c,nint p,nint m,nint e,nint k);
    [LibraryImport("libcrypto.so.3")] private static partial int EVP_DigestSign(nint c,[Out] byte[] s,ref nuint n,byte[] m,nuint l);
    [LibraryImport("libcrypto.so.3")] private static partial int EVP_DigestVerifyInit(nint c,nint p,nint m,nint e,nint k);
    [LibraryImport("libcrypto.so.3")] private static partial int EVP_DigestVerify(nint c,byte[] s,nuint n,byte[] m,nuint l);
    [LibraryImport("libc",StringMarshalling=StringMarshalling.Utf8,SetLastError=true)] private static partial int open(string path,int flags);
    [LibraryImport("libc",SetLastError=true)] private static partial int fsync(int fd);
    [LibraryImport("libc")] private static partial int close(int fd);
    private static byte[] Fill(int n,byte v)=>Enumerable.Repeat(v,n).ToArray();
    private static byte[] U64(ulong v){byte[] a=new byte[8];BinaryPrimitives.WriteUInt64BigEndian(a,v);return a;}
    private static void Need(bool ok){if(!ok)throw new InvalidOperationException("durable voter");}
    private static readonly byte[] Domain=Fill(16,7);
    private static byte[] Pub(byte i){
        nint k=EVP_PKEY_new_raw_private_key_ex(0,"ED25519",0,Fill(32,i),32);Need(k!=0);
        try{byte[] p=new byte[32];nuint n=32;Need(EVP_PKEY_get_raw_public_key(k,p,ref n)==1&&n==32);return p;}finally{EVP_PKEY_free(k);}
    }
    private static readonly byte[][] Keys=Enumerable.Range(1,5).Select(i=>Pub((byte)i)).ToArray();
    private static readonly byte[] Roster=SHA256.HashData([..Encoding.ASCII.GetBytes("atto-reference-roster-v1"),..Domain,5,..Enumerable.Range(1,5).SelectMany(i=>Fill(16,(byte)i).Concat(Keys[i-1]))]);
    private sealed record Vote(byte Id,ulong Ballot,ulong Prior,byte[] Value,byte[] Sig);
    private sealed record State(ulong Promise,ulong Accepted,byte[] Value);
    private static byte[] Message(byte kind,Vote v)=>[
        ..Encoding.ASCII.GetBytes("atto-reference-vote-v1"),kind,..Domain,..Roster,..Fill(16,v.Id),..U64(v.Ballot),
        ..(kind==1?(v.Prior==0?new byte[]{0}:new byte[]{1}.Concat(U64(v.Prior)).Concat(v.Value).ToArray()):v.Value)];
    private static Vote Sign(byte kind,Vote v){
        nint k=EVP_PKEY_new_raw_private_key_ex(0,"ED25519",0,Fill(32,v.Id),32),c=0;
        try{Need(k!=0);c=EVP_MD_CTX_new();Need(c!=0&&EVP_DigestSignInit(c,0,0,0,k)==1);
            byte[] m=Message(kind,v),s=new byte[64];nuint n=64;Need(EVP_DigestSign(c,s,ref n,m,(nuint)m.Length)==1&&n==64);return v with{Sig=s};
        }finally{if(c!=0)EVP_MD_CTX_free(c);if(k!=0)EVP_PKEY_free(k);}
    }
    private static bool Verify(byte kind,Vote v){
        if(v.Id<1||v.Id>5||v.Sig.Length!=64||v.Value.Length!=32)return false;
        nint k=EVP_PKEY_new_raw_public_key_ex(0,"ED25519",0,Keys[v.Id-1],32),c=0;
        try{if(k==0)return false;c=EVP_MD_CTX_new();byte[] m=Message(kind,v);return c!=0&&EVP_DigestVerifyInit(c,0,0,0,k)==1&&EVP_DigestVerify(c,v.Sig,64,m,(nuint)m.Length)==1;}
        finally{if(c!=0)EVP_MD_CTX_free(c);if(k!=0)EVP_PKEY_free(k);}
    }
    private static byte[]? Choose(ulong ballot,Vote[] proof,byte[] fallback){
        if(ballot==0||proof.Length<3||proof.Length>5||fallback.Length!=32)return null;
        var seen=new HashSet<byte>();var priors=new Dictionary<ulong,byte[]>();ulong high=0;byte[] selected=fallback;
        foreach(var v in proof){
            if(v.Ballot!=ballot||v.Prior>ballot||v.Prior==0&&!v.Value.SequenceEqual(new byte[32])||!seen.Add(v.Id)||!Verify(1,v))return null;
            if(v.Prior==0)continue;
            if(priors.TryGetValue(v.Prior,out var old)&&!old.SequenceEqual(v.Value))return null;
            priors[v.Prior]=v.Value;if(v.Prior>high){high=v.Prior;selected=v.Value;}
        }return selected;
    }
    private static bool Certify(ulong b,byte[] v,Vote[] votes)=>b!=0&&votes.Length>=3&&votes.Length<=5&&votes.Select(x=>x.Id).Distinct().Count()==votes.Length&&votes.All(x=>x.Ballot==b&&x.Value.SequenceEqual(v)&&Verify(2,x));
    // Sequential fixture: no concurrent handle, external rollback or untrusted directory support.
    private sealed class Voter(string dir,byte id){
        private string PathName=>Path.Combine(dir,"state");
        private byte[] Identity=>[..Domain,..Roster,..Fill(16,id)];
        private State Read(){
            using var f=new FileStream(PathName,FileMode.Open,FileAccess.Read,FileShare.Read);
            Need(f.Length==112);byte[] b=new byte[112];f.ReadExactly(b);Need(f.ReadByte()==-1);
            Need(b.AsSpan(0,64).SequenceEqual(Identity));ulong p=BinaryPrimitives.ReadUInt64BigEndian(b.AsSpan(64)),a=BinaryPrimitives.ReadUInt64BigEndian(b.AsSpan(72));
            Need(a<=p&&(a!=0||b.AsSpan(80).SequenceEqual(new byte[32])));return new(p,a,b[80..]);
        }
        private void Persist(State s){
            string temp=Path.Combine(dir,Guid.NewGuid().ToString("N"));
            try{
                using(var f=new FileStream(temp,FileMode.CreateNew,FileAccess.Write,FileShare.None)){f.Write([..Identity,..U64(s.Promise),..U64(s.Accepted),..s.Value]);f.Flush(true);}
                File.Move(temp,PathName,true);
                int fd=open(dir,0);Need(fd>=0);try{Need(fsync(fd)==0);}finally{close(fd);}
                var r=Read();Need(r.Promise==s.Promise&&r.Accepted==s.Accepted&&r.Value.SequenceEqual(s.Value));
            }finally{File.Delete(temp);}
        }
        internal void Init(){Need(!Directory.Exists(dir));Directory.CreateDirectory(dir);Persist(new(0,0,new byte[32]));}
        internal Vote? Prepare(ulong b){var s=Read();if(b==0||b<s.Promise)return null;Persist(s with{Promise=b});return Sign(1,new(id,b,s.Accepted,s.Value,[]));}
        internal Vote? Accept(ulong b,byte[] v,Vote[] proof){
            var selected=Choose(b,proof,v);if(selected==null||!selected.SequenceEqual(v))return null;
            var s=Read();if(b!=s.Promise||s.Accepted==b&&!s.Value.SequenceEqual(v))return null;
            Persist(new(b,b,v));return Sign(2,new(id,b,0,v,[]));
        }
    }

    // Fixed-roster fixture verifier, not a production Raft certificate.
    private sealed record EffectProof(byte Id,byte[] Sig);
    private static byte[] EffectMessage(byte resource,ulong epoch,long delta,byte decision,byte signer)=>[
        ..Encoding.ASCII.GetBytes("atto-committed-effect-fixture-v1\0"),..Domain,
        ..Convert.FromHexString("ff4859c23330a3cca4d8ad50591d85d308569547a148a030bbb3edc19355ee5d"),
        ..Fill(16,resource),..U64(epoch),..U64(unchecked((ulong)delta)),decision,signer];
    private static byte[] EffectSign(byte id,byte[] message){
        nint k=EVP_PKEY_new_raw_private_key_ex(0,"ED25519",0,Fill(32,id),32),c=0;
        try{Need(k!=0);c=EVP_MD_CTX_new();Need(c!=0&&EVP_DigestSignInit(c,0,0,0,k)==1);
            byte[] s=new byte[64];nuint n=64;Need(EVP_DigestSign(c,s,ref n,message,(nuint)message.Length)==1&&n==64);return s;
        }finally{if(c!=0)EVP_MD_CTX_free(c);if(k!=0)EVP_PKEY_free(k);}
    }
    private static bool EffectVerify(byte resource,ulong epoch,long delta,EffectProof[] proof){
        if(resource<1||resource>3||epoch!=1||delta!=(resource==1?-7:resource==2?7:0)||proof.Length<3||proof.Length>5)return false;
        var seen=new HashSet<byte>();
        foreach(var p in proof){
            if(p.Id<1||p.Id>5||p.Sig.Length!=64||!seen.Add(p.Id))return false;
            nint k=EVP_PKEY_new_raw_public_key_ex(0,"ED25519",0,Keys[p.Id-1],32),c=0;
            try{if(k==0)return false;c=EVP_MD_CTX_new();byte[] m=EffectMessage(resource,epoch,delta,1,p.Id);
                if(c==0||EVP_DigestVerifyInit(c,0,0,0,k)!=1||EVP_DigestVerify(c,p.Sig,64,m,(nuint)m.Length)!=1)return false;
            }finally{if(c!=0)EVP_MD_CTX_free(c);if(k!=0)EVP_PKEY_free(k);}
        }return true;
    }
    private static void EffectProofTest(){
        EffectProof[] all=Enumerable.Range(1,5).Select(i=>new EffectProof((byte)i,EffectSign((byte)i,EffectMessage(1,1,-7,1,(byte)i)))).ToArray();
        Need(all[0].Sig.SequenceEqual(Convert.FromHexString("68006438130ef21b608ea4d859988705f497e47520a09e9ba811063d490cfb1f90d1bb2e39d4d6b40416b3d47504fe008bdff254a89b021f5effafd5c2481006")));
        for(int mask=0;mask<32;mask++){var p=all.Where((_,i)=>(mask&(1<<i))!=0).ToArray();Need(EffectVerify(1,1,-7,p)==(p.Length>=3));}
        var proof=all[..3];Need(!EffectVerify(2,1,7,proof)&&!EffectVerify(1,2,-7,proof)&&!EffectVerify(1,1,-8,proof));
        proof[1]=proof[0];Need(!EffectVerify(1,1,-7,proof));
        for(int bit=0;bit<512;bit++){byte[] s=(byte[])all[1].Sig.Clone();s[bit/8]^=(byte)(1<<(bit%8));proof[1]=new EffectProof(2,s);Need(!EffectVerify(1,1,-7,proof));}
        proof[1]=all[1];Need(EffectVerify(1,1,-7,proof));
        Console.WriteLine("NET_COMMITTED_EFFECT_PROOF_PASS subsets=32 bitflips=512 golden=1 guest_atto=0");
    }

    internal static void Run(){
        EffectProofTest();
        string root=Path.Combine(Path.GetTempPath(),"atto-voters-"+Guid.NewGuid().ToString("N"));Directory.CreateDirectory(root);
        try{
            Voter V(int i)=>new(Path.Combine(root,"v"+i),(byte)i);
            for(int i=1;i<=5;i++)V(i).Init();
            byte[] a=Fill(32,8),b=Fill(32,9);
            Vote[] first=Enumerable.Range(1,3).Select(i=>V(i).Prepare(1)!).ToArray();
            Need(V(1).Accept(1,a,first[..2])==null);
            Vote[] old=Enumerable.Range(1,3).Select(i=>V(i).Accept(1,a,first)!).ToArray();
            Need(Certify(1,a,old)&&!Certify(1,a,old[..2]));Need(V(1).Accept(1,b,first)==null);
            Vote[] next=Enumerable.Range(3,3).Select(i=>V(i).Prepare(ulong.MaxValue)!).ToArray();
            Need(Choose(ulong.MaxValue,next,b)!.SequenceEqual(a));
            var malformed=(Vote[])next.Clone();malformed[1]=malformed[1] with{Value=Fill(32,1)};
            Need(Choose(ulong.MaxValue,malformed,b)==null);
            string state=Path.Combine(root,"v4","state");byte[] saved=File.ReadAllBytes(state);
            void RejectStore(byte[] contents){
                File.WriteAllBytes(state,contents);bool rejected=false;
                try{V(4).Prepare(ulong.MaxValue);}catch(InvalidOperationException){rejected=true;}
                Need(rejected);
            }
            try{byte[] corrupt=(byte[])saved.Clone();corrupt[80]=1;RejectStore(corrupt);RejectStore(new byte[111]);RejectStore(new byte[113]);}finally{File.WriteAllBytes(state,saved);}
            Console.WriteLine("NET_VOTER_CANONICAL_READ_PASS malformed=4 guest_atto=0");Need(V(3).Prepare(1)==null);Need(V(4).Accept(ulong.MaxValue,b,next)==null);
            var bad=(Vote[])next.Clone();byte[] sig=(byte[])bad[0].Sig.Clone();sig[0]^=1;bad[0]=bad[0] with{Sig=sig};Need(V(4).Accept(ulong.MaxValue,a,bad)==null);
            Vote[] final=Enumerable.Range(3,3).Select(i=>V(i).Accept(ulong.MaxValue,a,next)!).ToArray();
            Need(Certify(ulong.MaxValue,a,final)&&!Certify(ulong.MaxValue,b,final));Need(V(3).Accept(ulong.MaxValue,a,next)!=null);
            Console.WriteLine("NET_DURABLE_VOTER_PASS voters=5 quorum=3 takeover=1 guest_atto=0");
        }finally{Directory.Delete(root,true);}
    }
}
