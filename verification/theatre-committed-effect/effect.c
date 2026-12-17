/* Host-authenticated fixed roster, private synchronous Wasm instance.
 * Guest constructs exact signed bytes and enforces scope and distinct signers.
 * No durable state, crypto or production guest in this fixture. */
typedef unsigned char u8;
typedef unsigned int u32;
static u8 input[5],message[115];
u8 *effect_input(void){return input;}
u8 *effect_message(void){return message;}
u32 effect_encode(u32 r,u32 id){
 const u8 tag[]="atto-committed-effect-fixture-v1";
 const u8 scope[32]={0xff,0x48,0x59,0xc2,0x33,0x30,0xa3,0xcc,0xa4,0xd8,0xad,0x50,0x59,0x1d,0x85,0xd3,0x08,0x56,0x95,0x47,0xa1,0x48,0xa0,0x30,0xbb,0xb3,0xed,0xc1,0x93,0x55,0xee,0x5d};
 for(u32 i=0;i<115;i++)message[i]=0;
 if(r<1||r>3||id<1||id>5)return 0;
 u32 n=0;for(u32 i=0;i<sizeof tag;i++)message[n++]=tag[i];
 for(u32 i=0;i<16;i++)message[n++]=7;
 for(u32 i=0;i<32;i++)message[n++]=scope[i];
 for(u32 i=0;i<16;i++)message[n++]=(u8)r;
 n+=7;message[n++]=1;
 for(u32 i=0;i<7;i++)message[n++]=(u8)(r==1?255:0);
 message[n++]=(u8)(r==1?249:r==2?7:0);
 message[n++]=1;message[n++]=(u8)id;
 return n;
}
u32 effect_gate(u32 n,u32 authenticated){
 if(n<3||n>5||authenticated!=((1u<<n)-1))return 0;
 u32 seen=0;
 for(u32 i=0;i<n;i++){
  u32 id=input[i];if(id<1||id>5)return 0;
  u32 bit=1u<<(id-1);if(seen&bit)return 0;seen|=bit;
 }
 return 1;
}
