/* Fixed five-voter, single-slot crash-fault reference. NOT Raft.
 * Trusted enrollment, unique ballot owners, local SQLite files. */
#define _POSIX_C_SOURCE 200809L
#include <openssl/evp.h>
#include <sqlite3.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

typedef struct { unsigned id; uint64_t ballot,prior; unsigned char value[32],sig[64]; } Vote;
typedef struct { uint64_t promise,accepted; unsigned char value[32]; } State;
static unsigned char domain[16],roster[32],keys[5][32];
static void need(int ok){if(!ok){fputs("durable voter failure\n",stderr);exit(1);}}
static void put64(unsigned char *b,uint64_t v){for(unsigned i=0;i<8;i++)b[i]=(unsigned char)(v>>(56-8*i));}
static uint64_t get64(const unsigned char *b){uint64_t v=0;for(unsigned i=0;i<8;i++)v=(v<<8)|b[i];return v;}
static EVP_PKEY *priv(unsigned id){unsigned char b[32];memset(b,(int)id,32);return EVP_PKEY_new_raw_private_key(EVP_PKEY_ED25519,NULL,b,32);}
static void init(void){
    memset(domain,7,16);
    EVP_MD_CTX *c=EVP_MD_CTX_new();need(c!=NULL&&EVP_DigestInit_ex(c,EVP_sha256(),NULL)==1);
    static const char tag[]="atto-reference-roster-v1";unsigned char count=5;
    need(EVP_DigestUpdate(c,tag,sizeof tag-1)==1&&EVP_DigestUpdate(c,domain,16)==1&&EVP_DigestUpdate(c,&count,1)==1);
    for(unsigned i=1;i<=5;i++){
        EVP_PKEY *k=priv(i);size_t n=32;unsigned char id[16];memset(id,(int)i,16);
        need(k!=NULL&&EVP_PKEY_get_raw_public_key(k,keys[i-1],&n)==1&&n==32);
        EVP_PKEY_free(k);need(EVP_DigestUpdate(c,id,16)==1&&EVP_DigestUpdate(c,keys[i-1],32)==1);
    }
    unsigned n=0;need(EVP_DigestFinal_ex(c,roster,&n)==1&&n==32);EVP_MD_CTX_free(c);
}
static size_t message(unsigned char b[160],unsigned kind,const Vote *v){
    static const char tag[]="atto-reference-vote-v1";size_t n=sizeof tag-1;
    memcpy(b,tag,n);b[n++]=(unsigned char)kind;memcpy(b+n,domain,16);n+=16;memcpy(b+n,roster,32);n+=32;
    memset(b+n,(int)v->id,16);n+=16;put64(b+n,v->ballot);n+=8;
    if(kind==1){b[n++]=v->prior?1:0;if(!v->prior)return n;put64(b+n,v->prior);n+=8;}
    memcpy(b+n,v->value,32);return n+32;
}
static int issue(unsigned kind,Vote *v){
    unsigned char b[160];size_t n=message(b,kind,v),sn=64;EVP_PKEY *k=priv(v->id);EVP_MD_CTX *c=EVP_MD_CTX_new();
    int ok=k&&c&&EVP_DigestSignInit(c,NULL,NULL,NULL,k)==1&&EVP_DigestSign(c,v->sig,&sn,b,n)==1&&sn==64;
    EVP_MD_CTX_free(c);EVP_PKEY_free(k);return ok;
}
static int verify(unsigned kind,const Vote *v){
    if(v->id<1||v->id>5)return 0;
    unsigned char b[160];size_t n=message(b,kind,v);
    EVP_PKEY *k=EVP_PKEY_new_raw_public_key(EVP_PKEY_ED25519,NULL,keys[v->id-1],32);EVP_MD_CTX *c=EVP_MD_CTX_new();
    int ok=k&&c&&EVP_DigestVerifyInit(c,NULL,NULL,NULL,k)==1&&EVP_DigestVerify(c,v->sig,64,b,n)==1;
    EVP_MD_CTX_free(c);EVP_PKEY_free(k);return ok;
}
static int choose(uint64_t ballot,const Vote *p,size_t n,const unsigned char fallback[32],unsigned char out[32]){
    if(!ballot||n<3||n>5)return 0;
    const unsigned char zero[32]={0};unsigned seen=0;uint64_t highest=0;memcpy(out,fallback,32);
    for(size_t i=0;i<n;i++){
        if(p[i].ballot!=ballot||p[i].prior>ballot||(!p[i].prior&&memcmp(p[i].value,zero,32))||!verify(1,&p[i]))return 0;
        unsigned bit=1u<<(p[i].id-1);if(seen&bit)return 0;seen|=bit;
        for(size_t j=0;j<i;j++)if(p[i].prior&&p[i].prior==p[j].prior&&memcmp(p[i].value,p[j].value,32))return 0;
        if(p[i].prior>highest){highest=p[i].prior;memcpy(out,p[i].value,32);}
    }return 1;
}
static int certify(uint64_t ballot,const unsigned char value[32],const Vote *p,size_t n){
    if(!ballot||n<3||n>5)return 0;
    unsigned seen=0;
    for(size_t i=0;i<n;i++){
        if(p[i].ballot!=ballot||memcmp(value,p[i].value,32)||!verify(2,&p[i]))return 0;
        unsigned bit=1u<<(p[i].id-1);if(seen&bit)return 0;seen|=bit;
    }return 1;
}
static int exec(sqlite3 *db,const char *sql){return sqlite3_exec(db,sql,NULL,NULL,NULL)==SQLITE_OK;}
static sqlite3 *open_db(const char *path,int create){
    sqlite3 *db=NULL;need(sqlite3_open_v2(path,&db,SQLITE_OPEN_READWRITE|(create?SQLITE_OPEN_CREATE:0),NULL)==SQLITE_OK);
    need(sqlite3_busy_timeout(db,5000)==SQLITE_OK);
    sqlite3_stmt *s=NULL;need(sqlite3_prepare_v2(db,"PRAGMA journal_mode=WAL",-1,&s,NULL)==SQLITE_OK);
    need(sqlite3_step(s)==SQLITE_ROW&&strcmp((const char*)sqlite3_column_text(s,0),"wal")==0);sqlite3_finalize(s);
    need(exec(db,"PRAGMA synchronous=FULL"));need(sqlite3_prepare_v2(db,"PRAGMA synchronous",-1,&s,NULL)==SQLITE_OK);
    need(sqlite3_step(s)==SQLITE_ROW&&sqlite3_column_int(s,0)==2);sqlite3_finalize(s);return db;
}
static int bind(sqlite3_stmt *s,int i,const void *b,int n){return sqlite3_bind_blob(s,i,b,n,SQLITE_TRANSIENT)==SQLITE_OK;}
static void provision(const char *path,unsigned id){
    need(access(path,F_OK)!=0);sqlite3 *db=open_db(path,1);
    need(exec(db,"BEGIN IMMEDIATE; CREATE TABLE state(slot INTEGER PRIMARY KEY CHECK(slot=1),domain BLOB NOT NULL,roster BLOB NOT NULL,id INTEGER NOT NULL,promise BLOB NOT NULL,accepted BLOB NOT NULL,value BLOB NOT NULL) STRICT;"));
    sqlite3_stmt *s=NULL;need(sqlite3_prepare_v2(db,"INSERT INTO state VALUES(1,?1,?2,?3,zeroblob(8),zeroblob(8),zeroblob(32))",-1,&s,NULL)==SQLITE_OK);
    need(bind(s,1,domain,16)&&bind(s,2,roster,32)&&sqlite3_bind_int(s,3,(int)id)==SQLITE_OK&&sqlite3_step(s)==SQLITE_DONE);
    sqlite3_finalize(s);need(exec(db,"COMMIT"));need(sqlite3_close(db)==SQLITE_OK);
}
static int read_state(sqlite3 *db,unsigned id,State *out){
    sqlite3_stmt *s=NULL;if(sqlite3_prepare_v2(db,"SELECT domain,roster,id,promise,accepted,value FROM state WHERE slot=1",-1,&s,NULL)!=SQLITE_OK)return 0;
    int ok=sqlite3_step(s)==SQLITE_ROW&&sqlite3_column_bytes(s,0)==16&&sqlite3_column_bytes(s,1)==32&&
      sqlite3_column_int(s,2)==(int)id&&sqlite3_column_bytes(s,3)==8&&sqlite3_column_bytes(s,4)==8&&sqlite3_column_bytes(s,5)==32&&
      sqlite3_column_type(s,0)==SQLITE_BLOB&&sqlite3_column_type(s,1)==SQLITE_BLOB&&sqlite3_column_type(s,3)==SQLITE_BLOB&&sqlite3_column_type(s,4)==SQLITE_BLOB&&sqlite3_column_type(s,5)==SQLITE_BLOB&&
      !memcmp(sqlite3_column_blob(s,0),domain,16)&&!memcmp(sqlite3_column_blob(s,1),roster,32);
    if(ok){out->promise=get64((const unsigned char*)sqlite3_column_blob(s,3));out->accepted=get64((const unsigned char*)sqlite3_column_blob(s,4));memcpy(out->value,sqlite3_column_blob(s,5),32);unsigned char zero[32]={0};ok=out->accepted<=out->promise&&(out->accepted||!memcmp(out->value,zero,32));}
    sqlite3_finalize(s);return ok;
}
static int write_state(sqlite3 *db,const State *v){
    sqlite3_stmt *s=NULL;unsigned char p[8],a[8];put64(p,v->promise);put64(a,v->accepted);
    int ok=sqlite3_prepare_v2(db,"UPDATE state SET promise=?1,accepted=?2,value=?3 WHERE slot=1",-1,&s,NULL)==SQLITE_OK&&bind(s,1,p,8)&&bind(s,2,a,8)&&bind(s,3,v->value,32)&&sqlite3_step(s)==SQLITE_DONE&&sqlite3_changes(db)==1;
    sqlite3_finalize(s);return ok;
}
static int vote(const char *path,unsigned id,unsigned kind,uint64_t ballot,const unsigned char value[32],const Vote *proof,size_t n,Vote *out){
    if(!ballot||id<1||id>5)return 0;
    unsigned char selected[32];if(kind==2&&(!choose(ballot,proof,n,value,selected)||memcmp(selected,value,32)))return 0;
    sqlite3 *db=open_db(path,0);State s;int ok=exec(db,"BEGIN IMMEDIATE")&&read_state(db,id,&s);
    if(ok){
        if(kind==1){if(ballot<s.promise)ok=0;else s.promise=ballot;}
        else if(ballot!=s.promise||(s.accepted==ballot&&memcmp(s.value,value,32)))ok=0;
        else{s.accepted=ballot;memcpy(s.value,value,32);}
    }
    if(ok){
        State actual;
        ok=write_state(db,&s)&&read_state(db,id,&actual)&&actual.promise==s.promise&&actual.accepted==s.accepted&&!memcmp(actual.value,s.value,32)&&exec(db,"COMMIT");
    }
    if(!ok)exec(db,"ROLLBACK");
    need(sqlite3_close(db)==SQLITE_OK);
    if(!ok)return 0;
    memset(out,0,sizeof *out);out->id=id;out->ballot=ballot;out->prior=kind==1?s.accepted:0;memcpy(out->value,s.value,32);
    return issue(kind,out);
}

// Fixed enrolled fixture attestation verifier, NOT a Raft issuance mechanism.
typedef struct {unsigned id;unsigned char sig[64];} EffectProof;
static size_t effect_message(unsigned char b[115],unsigned resource,uint64_t epoch,int64_t delta,unsigned decision,unsigned id){
    static const char tag[]="atto-committed-effect-fixture-v1";
    static const unsigned char scope[32]={0xff,0x48,0x59,0xc2,0x33,0x30,0xa3,0xcc,0xa4,0xd8,0xad,0x50,0x59,0x1d,0x85,0xd3,0x08,0x56,0x95,0x47,0xa1,0x48,0xa0,0x30,0xbb,0xb3,0xed,0xc1,0x93,0x55,0xee,0x5d};
    size_t n=sizeof tag;memcpy(b,tag,n);memset(b+n,7,16);n+=16;
    memcpy(b+n,scope,32);n+=32;memset(b+n,(int)resource,16);n+=16;
    put64(b+n,epoch);n+=8;put64(b+n,(uint64_t)delta);n+=8;
    b[n++]=(unsigned char)decision;b[n++]=(unsigned char)id;need(n==115);return n;
}
static int effect_verify(unsigned resource,uint64_t epoch,int64_t delta,const EffectProof *p,size_t n){
    if(resource<1||resource>3||epoch!=1||delta!=(resource==1?-7:resource==2?7:0)||n<3||n>5)return 0;
    unsigned seen=0;
    for(size_t i=0;i<n;i++){
        unsigned id=p[i].id;if(id<1||id>5)return 0;unsigned bit=1u<<(id-1);if(seen&bit)return 0;seen|=bit;
        unsigned char b[115];size_t len=effect_message(b,resource,epoch,delta,1,id);
        EVP_PKEY *k=EVP_PKEY_new_raw_public_key(EVP_PKEY_ED25519,NULL,keys[id-1],32);EVP_MD_CTX *c=EVP_MD_CTX_new();
        int ok=k&&c&&EVP_DigestVerifyInit(c,NULL,NULL,NULL,k)==1&&EVP_DigestVerify(c,p[i].sig,64,b,len)==1;
        EVP_MD_CTX_free(c);EVP_PKEY_free(k);if(!ok)return 0;
    }return 1;
}
// Decode records explicitly. Native struct padding is outside the wire format.
static int accept_frame(unsigned r, int64_t delta, const unsigned char *frame, size_t len){
    if(!frame || len != 195) return 0;
    EffectProof p[3];
    for(size_t i=0;i<3;i++){
        p[i].id=frame[i*65];
        memcpy(p[i].sig,frame+i*65+1,64);
    }
    return effect_verify(r,1,delta,p,3);
}

static void raft_effect_frames(void){
    static const char *digests[]={
        "3f8ac2c086d65c3e8b6b9e07e9ea3efee1964c52865eb12b87ad7f1fda3c720d",
        "06a02143214095152c72cc8bc98c6beaf511edf329aadd629b8741a17af65f43",
        "59f6920e9431d9bf89c18cdbbab89adad462a3241d4c7b1ba8b6d80b60326c93"
    };
    const int64_t deltas[]={-7,7,0};
    for(unsigned r=1;r<=3;r++){
        int64_t delta=deltas[r-1];
        unsigned char frame[196]={0}, digest[32];
        for(unsigned id=3;id<=5;id++){
            unsigned char b[115], *record=frame+65*(id-3);
            record[0]=(unsigned char)id;
            size_t n=effect_message(b,r,1,delta,1,id), sn=64;
            EVP_PKEY *k=priv(id);
            EVP_MD_CTX *ctx=EVP_MD_CTX_new();
            need(k && ctx && EVP_DigestSignInit(ctx,NULL,NULL,NULL,k)==1);
            need(EVP_DigestSign(ctx,record+1,&sn,b,n)==1 && sn==64);
            EVP_MD_CTX_free(ctx);
            EVP_PKEY_free(k);
        }
        unsigned len=0;
        need(EVP_Digest(frame,195,digest,&len,EVP_sha256(),NULL)==1 && len==32);
        char hex[65];
        for(unsigned i=0;i<32;i++) snprintf(hex+2*i,3,"%02x",(unsigned)digest[i]);
        need(!strcmp(hex,digests[r-1]));
        need(accept_frame(r,delta,frame,195));
        need(!accept_frame(r,delta,frame,196));
        for(size_t i=0;i<195;i++){
            need(!accept_frame(r,delta,frame,i));
            frame[i]^=1;
            need(!accept_frame(r,delta,frame,195));
            frame[i]^=1;
        }
        need(accept_frame(r,delta,frame,195));
        memcpy(frame+65,frame,65);
        need(!accept_frame(r,delta,frame,195));
    }
}

static void effect_proof_test(void){
    raft_effect_frames();
    static const unsigned char golden[64]={0x68,0x00,0x64,0x38,0x13,0x0e,0xf2,0x1b,0x60,0x8e,0xa4,0xd8,0x59,0x98,0x87,0x05,0xf4,0x97,0xe4,0x75,0x20,0xa0,0x9e,0x9b,0xa8,0x11,0x06,0x3d,0x49,0x0c,0xfb,0x1f,0x90,0xd1,0xbb,0x2e,0x39,0xd4,0xd6,0xb4,0x04,0x16,0xb3,0xd4,0x75,0x04,0xfe,0x00,0x8b,0xdf,0xf2,0x54,0xa8,0x9b,0x02,0x1f,0x5e,0xff,0xaf,0xd5,0xc2,0x48,0x10,0x06};
    EffectProof all[5],p[5];
    for(unsigned i=0;i<5;i++){
        all[i].id=i+1;unsigned char b[115];size_t n=effect_message(b,1,1,-7,1,i+1),sn=64;
        EVP_PKEY *k=priv(i+1);EVP_MD_CTX *c=EVP_MD_CTX_new();
        need(k&&c&&EVP_DigestSignInit(c,NULL,NULL,NULL,k)==1&&EVP_DigestSign(c,all[i].sig,&sn,b,n)==1&&sn==64);
        EVP_MD_CTX_free(c);EVP_PKEY_free(k);
    }
    need(!memcmp(all[0].sig,golden,64));
    for(unsigned m=0;m<32;m++){size_t n=0;for(unsigned i=0;i<5;i++)if(m&(1u<<i))p[n++]=all[i];need(effect_verify(1,1,-7,p,n)==(n>=3));}
    memcpy(p,all,sizeof p);need(!effect_verify(2,1,7,p,3)&&!effect_verify(1,2,-7,p,3)&&!effect_verify(1,1,-8,p,3));
    p[1]=p[0];need(!effect_verify(1,1,-7,p,3));p[1]=all[1];
    for(unsigned bit=0;bit<512;bit++){p[1].sig[bit/8]^=(unsigned char)(1u<<(bit%8));need(!effect_verify(1,1,-7,p,3));p[1].sig[bit/8]^=(unsigned char)(1u<<(bit%8));}
    need(effect_verify(1,1,-7,p,3));puts("NATIVE_COMMITTED_EFFECT_PROOF_PASS subsets=32 bitflips=512 golden=1 guest_atto=0");
}


// Fixed, trusted historical enrollment; signed-quorum wire, not a transition protocol.
static void history_digest(unsigned first,unsigned count,unsigned char out[32]){
    EVP_MD_CTX *c=EVP_MD_CTX_new();need(c&&EVP_DigestInit_ex(c,EVP_sha256(),NULL)==1);
    static const char tag[]="atto-reference-roster-v1";unsigned char countByte=(unsigned char)count;
    need(EVP_DigestUpdate(c,tag,sizeof tag-1)==1&&EVP_DigestUpdate(c,domain,16)==1&&EVP_DigestUpdate(c,&countByte,1)==1);
    for(unsigned i=first;i<first+count;i++){unsigned char pk[32],id[16];size_t n=32;EVP_PKEY *k=priv(i);
        need(k&&EVP_PKEY_get_raw_public_key(k,pk,&n)==1&&n==32);EVP_PKEY_free(k);memset(id,(int)i,16);
        need(EVP_DigestUpdate(c,id,16)==1&&EVP_DigestUpdate(c,pk,32)==1);}
    unsigned n=0;need(EVP_DigestFinal_ex(c,out,&n)==1&&n==32);EVP_MD_CTX_free(c);
}
static size_t history_message(unsigned char b[160],const unsigned char digest[32],const Vote *v){
    size_t n=message(b,2,v);memcpy(b+sizeof("atto-reference-vote-v1")-1+1+16,digest,32);return n;
}
static int history_verify(unsigned version,const unsigned char digest[32],const Vote *p,size_t n){
    if(version<1||version>3)return 0;
    unsigned first=version==1?1:4,count=version==3?3:5,seen=0;if(n<=count/2||n>count)return 0;
    unsigned char pinned[32],value[32];history_digest(first,count,pinned);memset(value,9,32);
    if(memcmp(digest,pinned,32))return 0;
    for(size_t j=0;j<n;j++){const Vote *v=&p[j];if(v->id<first||v->id>=first+count||v->ballot!=UINT64_MAX||memcmp(v->value,value,32))return 0;
        unsigned bit=1u<<(v->id-first);if(seen&bit)return 0;seen|=bit;
        unsigned char pk[32],b[160];size_t pn=32,len=history_message(b,pinned,v);EVP_PKEY *k=priv(v->id);
        int ok=k&&EVP_PKEY_get_raw_public_key(k,pk,&pn)==1&&pn==32;EVP_PKEY_free(k);if(!ok)return 0;
        k=EVP_PKEY_new_raw_public_key(EVP_PKEY_ED25519,NULL,pk,32);EVP_MD_CTX *c=EVP_MD_CTX_new();
        ok=k&&c&&EVP_DigestVerifyInit(c,NULL,NULL,NULL,k)==1&&EVP_DigestVerify(c,v->sig,64,b,len)==1;EVP_MD_CTX_free(c);EVP_PKEY_free(k);if(!ok)return 0;
    }return 1;
}
static void history_test(void){
    unsigned char d[3][32];Vote all[3][5],p[5];
    static const unsigned char golden[32]={0x99,0xd3,0x42,0xac,0xd1,0x17,0x03,0x68,0x06,0xce,0x0c,0x85,0xed,0x98,0xca,0x0e,0x28,0xa7,0xcd,0xa7,0xfb,0xa2,0x9c,0x8f,0xac,0x8f,0xac,0xce,0x55,0x42,0x53,0x5c};
    static const unsigned char small[32]={0x27,0x33,0xca,0xb9,0xb5,0xcb,0xed,0xb3,0xb1,0x19,0x51,0x34,0x04,0x23,0xac,0x84,0x99,0x65,0x10,0x71,0x33,0xfa,0x51,0x50,0x76,0x60,0x9e,0x01,0xaa,0x8c,0x3d,0x6c};
    for(unsigned v=0;v<3;v++){unsigned first=v?4:1,count=v==2?3:5;history_digest(first,count,d[v]);
        need(!memcmp(d[v],v==2?small:v?golden:roster,32));
        for(unsigned j=0;j<count;j++){Vote *a=&all[v][j];memset(a,0,sizeof *a);a->id=first+j;a->ballot=UINT64_MAX;memset(a->value,9,32);
            unsigned char b[160];size_t n=history_message(b,d[v],a),sn=64;EVP_PKEY *k=priv(a->id);EVP_MD_CTX *c=EVP_MD_CTX_new();
            need(k&&c&&EVP_DigestSignInit(c,NULL,NULL,NULL,k)==1&&EVP_DigestSign(c,a->sig,&sn,b,n)==1&&sn==64);EVP_MD_CTX_free(c);EVP_PKEY_free(k);}
        for(unsigned mask=0;mask<(1u<<count);mask++){size_t n=0;for(unsigned j=0;j<count;j++)if(mask&(1u<<j))p[n++]=all[v][j];need(history_verify(v+1,d[v],p,n)==(n>count/2));}
    }
    need(!history_verify(0,d[0],all[0],5)&&!history_verify(4,d[1],all[1],5)&&!history_verify(2,d[0],all[0],5));
    p[0]=all[0][0];p[1]=all[1][0];p[2]=all[1][1];need(!history_verify(1,d[0],p,3));
    p[0]=all[0][0];p[1]=all[0][0];p[2]=all[0][2];need(!history_verify(1,d[0],p,3));
    need(history_verify(1,d[0],all[0],5)&&history_verify(2,d[1],all[1],5));
    need(!history_verify(3,d[2],all[1],2)&&!history_verify(2,d[1],all[2],3));
    p[0]=all[2][0];p[1]=all[2][1];need(history_verify(3,d[2],p,2));
    for(unsigned bit=0;bit<512;bit++){p[1].sig[bit/8]^=(unsigned char)(1u<<(bit%8));need(!history_verify(3,d[2],p,2));p[1].sig[bit/8]^=(unsigned char)(1u<<(bit%8));}
    need(history_verify(3,d[2],p,2));puts("NATIVE_HISTORY_PASS subsets=72 goldens=3 bitflips=512 cross_roster=2 guest_atto=0");
}

int main(void){
    init();history_test();effect_proof_test();char root[]="/tmp/atto-native-voters-XXXXXX";need(mkdtemp(root)!=NULL);char paths[5][128];
    for(unsigned i=0;i<5;i++){need(snprintf(paths[i],sizeof paths[i],"%s/v%u",root,i+1)>0);provision(paths[i],i+1);}
    unsigned char a[32],b[32],selected[32];memset(a,8,32);memset(b,9,32);
    Vote first[3],old[3],second[3],next[3],tmp;
    for(unsigned i=0;i<3;i++)need(vote(paths[i],i+1,1,1,a,NULL,0,&first[i]));
    need(!vote(paths[0],1,2,1,a,first,2,&tmp));
    for(unsigned i=0;i<3;i++)need(vote(paths[i],i+1,2,1,a,first,3,&old[i]));
    need(certify(1,a,old,3)&&!certify(1,a,old,2));need(!vote(paths[0],1,2,1,b,first,3,&tmp));
    for(unsigned i=0;i<3;i++)need(vote(paths[i+2],i+3,1,UINT64_MAX,b,NULL,0,&second[i]));
    need(choose(UINT64_MAX,second,3,b,selected)&&!memcmp(selected,a,32));
    need(!vote(paths[2],3,1,1,a,NULL,0,&tmp));need(!vote(paths[3],4,2,UINT64_MAX,b,second,3,&tmp));
    second[1].sig[0]^=1;need(!vote(paths[3],4,2,UINT64_MAX,a,second,3,&tmp));second[1].sig[0]^=1;
    sqlite3 *db=open_db(paths[3],0);need(exec(db,"CREATE TRIGGER fail BEFORE UPDATE ON state BEGIN SELECT RAISE(ABORT,'fixture'); END;"));sqlite3_close(db);
    need(!vote(paths[3],4,2,UINT64_MAX,a,second,3,&tmp));db=open_db(paths[3],0);State s;need(read_state(db,4,&s)&&s.accepted==0);need(exec(db,"DROP TRIGGER fail"));sqlite3_close(db);
    // Trigger rewrites a successful UPDATE: readback must force rollback.
    db=open_db(paths[3],0);need(exec(db,"CREATE TRIGGER rewrite AFTER UPDATE ON state BEGIN UPDATE state SET value=zeroblob(32) WHERE slot=1; END"));sqlite3_close(db);
    need(!vote(paths[3],4,2,UINT64_MAX,a,second,3,&tmp));
    db=open_db(paths[3],0);need(read_state(db,4,&s)&&s.accepted==0);need(exec(db,"DROP TRIGGER rewrite"));sqlite3_close(db);
    // Absent prior is canonical zero, even though those value bytes are not signed.
    Vote malformed[3];memcpy(malformed,second,sizeof malformed);malformed[1].value[0]=1;
    need(!choose(UINT64_MAX,malformed,3,b,selected));
    db=open_db(paths[3],0);need(exec(db,"UPDATE state SET value=randomblob(32) WHERE slot=1"));need(!read_state(db,4,&s));
    need(exec(db,"UPDATE state SET value=zeroblob(32) WHERE slot=1"));need(read_state(db,4,&s)&&s.accepted==0);sqlite3_close(db);
    puts("NATIVE_VOTER_READBACK_PASS rewrite=1 absent_prior=2 guest_atto=0");
    for(unsigned i=0;i<3;i++)need(vote(paths[i+2],i+3,2,UINT64_MAX,a,second,3,&next[i]));
    need(certify(UINT64_MAX,a,next,3)&&!certify(UINT64_MAX,b,next,3));need(!vote(paths[0],2,1,2,a,NULL,0,&tmp));
    for(unsigned i=0;i<5;i++)need(unlink(paths[i])==0);
    need(rmdir(root)==0);
    puts("NATIVE_DURABLE_VOTER_PASS voters=5 quorum=3 rollback=1 takeover=1 guest_atto=0");return 0;
}
