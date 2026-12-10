#include "MultiPoolReservationLedgerV1.hpp"
#include <cstdlib>
#include <iostream>
using L=atto_multi_pool_v1::Ledger<3,2>;
static void need(bool b){if(!b)std::abort();}
int main(){
    constexpr std::uint64_t M=std::numeric_limits<std::uint64_t>::max();
    constexpr std::array<std::uint64_t,4> vals{0,1,M-1,M};
    unsigned long long cases=0,accepted=0,denied=0,zero=0;
    for(auto a:vals)for(auto b:vals)for(auto c:vals){
        L::Counts cap{a,b,c};
        for(unsigned mask=0;mask<8;++mask){
            L::Counts peer{};for(unsigned i=0;i<3;++i)peer[i]=(mask&(1u<<i))?cap[i]:0;
            for(unsigned code=0;code<125;++code){
                L l(cap);auto p=l.reserve({peer[0],peer[1],peer[2]});need(bool(p));
                L::Request req{};L::Counts expect=peer;bool selected=false,fit=true;unsigned x=code;
                for(unsigned i=0;i<3;++i,x/=5){unsigned d=x%5;if(!d)continue;selected=true;req[i]=vals[d-1];
                    // Independent wide arithmetic, no subtraction-based headroom calculation.
                    unsigned __int128 s=static_cast<unsigned __int128>(peer[i])+*req[i];
                    if(s>cap[i])fit=false;else expect[i]=static_cast<std::uint64_t>(s);
                }
                auto r=l.reserve(req);need(bool(r)==(selected&&fit));
                if(r){++accepted;if(expect==peer)++zero;need(l.used()==expect);need(!l.reserve({0,0,0}));need(l.used()==expect);need(l.acknowledge_reclaim(*r));need(!l.acknowledge_reclaim(*r));}
                else{++denied;need(l.used()==peer);}
                need(l.used()==peer);need(l.acknowledge_reclaim(*p));need(l.used()==L::Counts{});++cases;
            }
        }
    }
    need(cases==64000&&accepted+denied==cases&&zero>0);
    std::cout<<"CROSS_POOL_NATIVE_PASS cases="<<cases<<" accepted="<<accepted<<" denied="<<denied<<" zero_admissions="<<zero<<'\n';
}
