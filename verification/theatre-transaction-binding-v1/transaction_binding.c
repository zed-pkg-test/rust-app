/* Candidate freestanding Wasm wire witness. Host hashes canonical bytes and
 * authenticates receipts; this module does not verify signatures or durable
 * authority. It is not an Atto guest or production runtime. */
typedef unsigned char u8;
typedef unsigned int u32;
enum { MAX=32, RECORD=56, PREFIX=48, RECEIPT=88 };
static u8 input[PREFIX+MAX*RECORD];
static u8 evidence[32+MAX*RECEIPT];
static u8 output[16+PREFIX+1+MAX*RECORD];
static const u8 plan_tag[]="atto-tx-plan-v1";
static const u8 decision_tag[]="atto-tx-decision-v1";
u8 *tx_input(void){return input;}
u8 *tx_evidence(void){return evidence;}
u8 *tx_output(void){return output;}
static void copy(u8 *out,const u8 *in,u32 n){for(u32 i=0;i<n;i++)out[i]=in[i];}
static int cmp(const u8 *a,const u8 *b,u32 n){for(u32 i=0;i<n;i++){if(a[i]!=b[i])return a[i]<b[i]?-1:1;}return 0;}
static int nonzero(const u8 *a,u32 n){for(u32 i=0;i<n;i++)if(a[i])return 1;return 0;}
static const u8 *part(u32 i){return input+PREFIX+i*RECORD;}
static int order(u32 n,u8 idx[MAX]){
  if(n<1||n>MAX||!nonzero(input,16)||!nonzero(input+16,16)||!nonzero(input+32,16))return 0;
  for(u32 i=0;i<n;i++){
    if(!nonzero(part(i),16)||!nonzero(part(i)+16,8))return 0;
    u32 j=i;
    while(j&&cmp(part(i),part(idx[j-1]),16)<0){idx[j]=idx[j-1];j--;}
    idx[j]=(u8)i;
  }
  for(u32 i=1;i<n;i++)if(!cmp(part(idx[i-1]),part(idx[i]),16))return 0;
  return 1;
}
u32 tx_plan(u32 n){
  u8 idx[MAX];
  if(!order(n,idx))return 0;
  u32 p=0;copy(output+p,plan_tag,sizeof plan_tag);p+=sizeof plan_tag;
  copy(output+p,input,PREFIX);p+=PREFIX;output[p++]=(u8)n;
  for(u32 i=0;i<n;i++){copy(output+p,part(idx[i]),RECORD);p+=RECORD;}
  return p;
}
u32 tx_decision(u32 outcome){
  if(outcome!=1&&outcome!=2)return 0;
  u32 p=0;copy(output+p,decision_tag,sizeof decision_tag);p+=sizeof decision_tag;
  copy(output+p,evidence,32);p+=32;output[p++]=(u8)outcome;return p;
}
int tx_complete(u32 n,u32 m){
  u8 idx[MAX];u32 seen=0;
  if(n!=m||!order(n,idx))return 0;
  for(u32 i=0;i<m;i++){
    const u8 *r=evidence+32+i*RECEIPT;
    if(cmp(r,evidence,32))return 0;
    u32 j=0;while(j<n&&cmp(r+32,part(idx[j]),16))j++;
    if(j==n||(seen&(1u<<j))||cmp(r+32,part(idx[j]),RECORD))return 0;
    seen|=1u<<j;
  }
  return 1;
}
