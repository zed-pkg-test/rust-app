import java.nio.ByteBuffer;
import java.nio.channels.FileChannel;
import java.nio.channels.FileLock;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.security.*;
import java.security.spec.PKCS8EncodedKeySpec;
import java.security.spec.X509EncodedKeySpec;
import java.util.*;

/** Fixed-roster single-slot host reference; not Raft or an Atto guest.
 * Trusted directory and unique ballot ownership are assumptions. */
public final class DurableVoterReference {
    private static final HexFormat HEX=HexFormat.of();
    private static byte[] fill(int n,int v){byte[] b=new byte[n];Arrays.fill(b,(byte)v);return b;}
    private static byte[] join(byte[]... a){int n=0;for(byte[] b:a)n+=b.length;ByteBuffer out=ByteBuffer.allocate(n);for(byte[] b:a)out.put(b);return out.array();}
    private static byte[] ascii(String s){return s.getBytes(StandardCharsets.US_ASCII);}
    private static byte[] u64(long v){return ByteBuffer.allocate(8).putLong(v).array();}
    private static final byte[] DOMAIN=fill(16,7);
    private static final String[] PUBS={
        "8a88e3dd7409f195fd52db2d3cba5d72ca6709bf1d94121bf3748801b40f6f5c",
        "8139770ea87d175f56a35466c34c7ecccb8d8a91b4ee37a25df60f5b8fc9b394",
        "ed4928c628d1c2c6eae90338905995612959273a5c63f93636c14614ac8737d1",
        "ca93ac1705187071d67b83c7ff0efe8108e8ec4530575d7726879333dbdabe7c",
        "6e7a1cdd29b0b78fd13af4c5598feff4ef2a97166e3ca6f2e4fbfccd80505bf1"
    };
    private static final byte[] ROSTER;
    static{
        try{MessageDigest h=MessageDigest.getInstance("SHA-256");h.update(ascii("atto-reference-roster-v1"));h.update(DOMAIN);h.update((byte)5);
            for(int i=1;i<=5;i++){h.update(fill(16,i));h.update(HEX.parseHex(PUBS[i-1]));}ROSTER=h.digest();
        }catch(GeneralSecurityException e){throw new ExceptionInInitializerError(e);}
    }
    private static PrivateKey priv(int i)throws GeneralSecurityException{return KeyFactory.getInstance("Ed25519").generatePrivate(new PKCS8EncodedKeySpec(join(HEX.parseHex("302e020100300506032b657004220420"),fill(32,i))));}
    private static PublicKey pub(int i)throws GeneralSecurityException{return KeyFactory.getInstance("Ed25519").generatePublic(new X509EncodedKeySpec(join(HEX.parseHex("302a300506032b6570032100"),HEX.parseHex(PUBS[i-1]))));}
    private static byte[] sign(int i,byte[] m)throws GeneralSecurityException{Signature s=Signature.getInstance("Ed25519");s.initSign(priv(i));s.update(m);return s.sign();}
    private static boolean verify(int i,byte[] m,byte[] sig)throws GeneralSecurityException{if(i<1||i>5||sig.length!=64)return false;Signature s=Signature.getInstance("Ed25519");s.initVerify(pub(i));s.update(m);return s.verify(sig);}
    private record State(long promise,long accepted,byte[] value){}
    private record Vote(int id,long ballot,long prior,byte[] value,byte[] sig){}
    private static byte[] message(int kind,Vote v){
        byte[] prefix=join(ascii("atto-reference-vote-v1"),new byte[]{(byte)kind},DOMAIN,ROSTER,fill(16,v.id),u64(v.ballot));
        return kind==1?join(prefix,new byte[]{(byte)(v.prior==0?0:1)},v.prior==0?new byte[0]:join(u64(v.prior),v.value)):join(prefix,v.value);
    }
    private static Vote signed(int kind,int id,long ballot,long prior,byte[] value)throws GeneralSecurityException{
        Vote v=new Vote(id,ballot,prior,value,new byte[0]);return new Vote(id,ballot,prior,value,sign(id,message(kind,v)));
    }
    private static byte[] choose(long b,List<Vote> proof,byte[] fallback)throws GeneralSecurityException{
        if(b==0||proof.size()<3||proof.size()>5||fallback.length!=32)throw new IllegalArgumentException("quorum");
        Set<Integer> seen=new HashSet<>();Map<Long,byte[]> prior=new HashMap<>();long highest=0;byte[] selected=fallback;
        for(Vote v:proof){
            if(v.ballot!=b||v.value.length!=32||v.prior==0&&!Arrays.equals(v.value,new byte[32])||!seen.add(v.id)||Long.compareUnsigned(v.prior,b)>0||!verify(v.id,message(1,v),v.sig))throw new IllegalArgumentException("proof");
            if(v.prior!=0){byte[] old=prior.putIfAbsent(v.prior,v.value);if(old!=null&&!Arrays.equals(old,v.value))throw new IllegalArgumentException("conflict");
                if(Long.compareUnsigned(v.prior,highest)>0){highest=v.prior;selected=v.value;}}
        }return selected;
    }
    private static boolean certify(long b,byte[] v,List<Vote> proof)throws GeneralSecurityException{
        if(b==0||proof.size()<3||proof.size()>5)return false;Set<Integer> seen=new HashSet<>();
        for(Vote a:proof)if(a.ballot!=b||!Arrays.equals(a.value,v)||!seen.add(a.id)||!verify(a.id,message(2,a),a.sig))return false;
        return true;
    }
    private static final class Voter {
        final Path dir,file,lock;final int id;
        Voter(Path dir,int id,boolean create)throws Exception{
            if(id<1||id>5)throw new IllegalArgumentException("id");
            this.dir=dir;this.id=id;file=dir.resolve("state");lock=dir.resolve("lock");
            if(create){Files.createDirectory(dir);Files.createFile(lock);persist(new State(0,0,new byte[32]));}
            else read();
        }
        private byte[] identity(){return join(DOMAIN,ROSTER,fill(16,id));}
        private State read()throws Exception{
            ByteBuffer b=ByteBuffer.allocate(112);
            try(FileChannel c=FileChannel.open(file,StandardOpenOption.READ)){
                if(c.size()!=112)throw new IllegalArgumentException("state length");
                while(b.hasRemaining())if(c.read(b)<=0)throw new IllegalArgumentException("truncated state");
                if(c.read(ByteBuffer.allocate(1))!=-1)throw new IllegalArgumentException("oversized state");
            }
            b.flip();byte[] ident=new byte[64];b.get(ident);
            if(!Arrays.equals(ident,identity()))throw new IllegalArgumentException("identity");
            long p=b.getLong(),a=b.getLong();byte[] v=new byte[32];b.get(v);
            if(Long.compareUnsigned(a,p)>0||a==0&&!Arrays.equals(v,new byte[32]))throw new IllegalArgumentException("state");
            return new State(p,a,v);
        }
        private void persist(State s)throws Exception{
            Path temp=Files.createTempFile(dir,".state-",".tmp");
            try{
                try(FileChannel c=FileChannel.open(temp,StandardOpenOption.WRITE)){
                    ByteBuffer b=ByteBuffer.wrap(join(identity(),u64(s.promise),u64(s.accepted),s.value));while(b.hasRemaining())c.write(b);c.force(true);
                }
                Files.move(temp,file,StandardCopyOption.ATOMIC_MOVE,StandardCopyOption.REPLACE_EXISTING);
                try(FileChannel c=FileChannel.open(dir,StandardOpenOption.READ)){c.force(true);}
                State actual=read();if(actual.promise!=s.promise||actual.accepted!=s.accepted||!Arrays.equals(actual.value,s.value))throw new IllegalArgumentException("state readback");
            }finally{Files.deleteIfExists(temp);}
        }
        Vote prepare(long b)throws Exception{
            try(FileChannel c=FileChannel.open(lock,StandardOpenOption.WRITE);FileLock l=c.lock()){
                if(!l.isValid())throw new IllegalStateException("lock");State s=read();
                if(b==0||Long.compareUnsigned(b,s.promise)<0)throw new IllegalArgumentException("stale");
                persist(new State(b,s.accepted,s.value));return signed(1,id,b,s.accepted,s.value);
            }
        }
        Vote accept(long b,byte[] value,List<Vote> proof)throws Exception{
            if(!Arrays.equals(choose(b,proof,value),value))throw new IllegalArgumentException("highest prior");
            try(FileChannel c=FileChannel.open(lock,StandardOpenOption.WRITE);FileLock l=c.lock()){
                if(!l.isValid())throw new IllegalStateException("lock");State s=read();
                if(b!=s.promise||s.accepted==b&&!Arrays.equals(value,s.value))throw new IllegalArgumentException("stale/conflict");
                persist(new State(b,b,value));return signed(2,id,b,0,value);
            }
        }
    }
    private static void check(boolean b){if(!b)throw new AssertionError("voter");}
    @FunctionalInterface private interface Action{void run()throws Exception;}
    private static void reject(Action a)throws Exception{try{a.run();}catch(IllegalArgumentException|GeneralSecurityException e){return;}throw new AssertionError("accepted invalid");}

    // Fixed enrollment fixture verifier; issuing keys are test-only.
    private record EffectProof(int id,byte[] sig){}
    private static byte[] effectMessage(int resource,long epoch,long delta,int decision,int signer){
        return join(ascii("atto-committed-effect-fixture-v1\0"),fill(16,7),HEX.parseHex("ff4859c23330a3cca4d8ad50591d85d308569547a148a030bbb3edc19355ee5d"),fill(16,resource),u64(epoch),u64(delta),new byte[]{(byte)decision,(byte)signer});
    }
    private static boolean effectVerify(int resource,long epoch,long delta,List<EffectProof> proof){
        if(resource<1||resource>3||epoch!=1||delta!=(resource==1?-7:resource==2?7:0)||proof.size()<3||proof.size()>5)return false;
        Set<Integer> seen=new HashSet<>();
        for(EffectProof p:proof){
            if(p.id<1||p.id>5||!seen.add(p.id))return false;
            try{if(!verify(p.id,effectMessage(resource,epoch,delta,1,p.id),p.sig))return false;}
            catch(GeneralSecurityException e){return false;}
        }return true;
    }
    private static void effectProofTest()throws Exception{
        List<EffectProof> all=new ArrayList<>();
        for(int i=1;i<=5;i++)all.add(new EffectProof(i,sign(i,effectMessage(1,1,-7,1,i))));
        check(HEX.formatHex(all.get(0).sig).equals("68006438130ef21b608ea4d859988705f497e47520a09e9ba811063d490cfb1f90d1bb2e39d4d6b40416b3d47504fe008bdff254a89b021f5effafd5c2481006"));
        for(int m=0;m<32;m++){List<EffectProof> p=new ArrayList<>();for(int i=0;i<5;i++)if((m&(1<<i))!=0)p.add(all.get(i));check(effectVerify(1,1,-7,p)==(p.size()>=3));}
        List<EffectProof> p=new ArrayList<>(all.subList(0,3));
        check(!effectVerify(2,1,7,p)&&!effectVerify(1,2,-7,p)&&!effectVerify(1,1,-8,p));
        p.set(1,p.get(0));check(!effectVerify(1,1,-7,p));p.set(1,all.get(1));
        for(int bit=0;bit<512;bit++){byte[] b=all.get(1).sig.clone();b[bit/8]^=(byte)(1<<(bit%8));p.set(1,new EffectProof(2,b));check(!effectVerify(1,1,-7,p));}
        p.set(1,all.get(1));check(effectVerify(1,1,-7,p));
        System.out.println("JAVA_COMMITTED_EFFECT_PROOF_PASS subsets=32 bitflips=512 golden=1 guest_atto=0");
    }
    public static void main(String[] args)throws Exception{
        effectProofTest();
        Path root=Files.createTempDirectory("atto-voters-");
        try{
            for(int i=1;i<=5;i++){new Voter(root.resolve("v"+i),i,true);byte[] m=fill(32,8);check(verify(i,m,sign(i,m)));}
            byte[] a=fill(32,8),b=fill(32,9);List<Vote> first=new ArrayList<>(),accepted=new ArrayList<>();
            for(int i=1;i<=3;i++)first.add(new Voter(root.resolve("v"+i),i,false).prepare(1));
            reject(()->new Voter(root.resolve("v1"),1,false).accept(1,a,first.subList(0,2)));
            for(int i=1;i<=3;i++)accepted.add(new Voter(root.resolve("v"+i),i,false).accept(1,a,first));
            check(certify(1,a,accepted));check(!certify(1,a,accepted.subList(0,2)));
            reject(()->new Voter(root.resolve("v1"),1,false).accept(1,b,first));
            long hi=-1L;List<Vote> second=new ArrayList<>(),next=new ArrayList<>();
            for(int i=3;i<=5;i++)second.add(new Voter(root.resolve("v"+i),i,false).prepare(hi));
            check(Arrays.equals(choose(hi,second,b),a));
            Vote empty=second.get(1);List<Vote> noncanonical=new ArrayList<>(second);
            noncanonical.set(1,new Vote(empty.id,empty.ballot,0,fill(32,1),empty.sig));
            reject(()->choose(hi,noncanonical,b));
            Path corrupted=root.resolve("v4").resolve("state");byte[] before=Files.readAllBytes(corrupted);
            try{
                byte[] invalid=before.clone();invalid[80]=1;Files.write(corrupted,invalid);reject(()->new Voter(root.resolve("v4"),4,false));
                Files.write(corrupted,new byte[113]);reject(()->new Voter(root.resolve("v4"),4,false));
                Files.write(corrupted,new byte[111]);reject(()->new Voter(root.resolve("v4"),4,false));
            }finally{Files.write(corrupted,before);}
            System.out.println("JAVA_VOTER_CANONICAL_READ_PASS malformed=4 guest_atto=0");
            reject(()->new Voter(root.resolve("v3"),3,false).prepare(1));
            reject(()->new Voter(root.resolve("v4"),4,false).accept(hi,b,second));
            Vote v=second.get(0);byte[] sig=v.sig.clone();sig[0]^=1;List<Vote> bad=new ArrayList<>(second);bad.set(0,new Vote(v.id,v.ballot,v.prior,v.value,sig));
            reject(()->new Voter(root.resolve("v4"),4,false).accept(hi,a,bad));
            for(int i=3;i<=5;i++)next.add(new Voter(root.resolve("v"+i),i,false).accept(hi,a,second));
            check(certify(hi,a,next));check(!certify(hi,b,next));
            reject(()->new Voter(root.resolve("v1"),2,false));
            System.out.println("JAVA_DURABLE_VOTER_PASS voters=5 quorum=3 takeover=1 guest_atto=0");
        }finally{try(var stream=Files.walk(root)){for(Path p:stream.sorted(Comparator.reverseOrder()).toList())Files.delete(p);}}
    }
}
