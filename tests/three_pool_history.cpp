#include "MultiPoolReservationLedgerV1.hpp"
#include <array>
#include <atomic>
#include <barrier>
#include <cstdlib>
#include <iostream>
#include <thread>
#include <vector>
using L=atto_multi_pool_v1::Ledger<3,3>;
using C=L::Counts;
struct Event { unsigned who=0, kind=0, begin=0,end=0; bool ok=false; C req{}; };
struct State { std::array<bool,4> live{}; C used{}; };
static void need(bool b){if(!b)std::abort();}
static bool search(const std::vector<Event>& es, C cap, unsigned mask, State s){
    if(mask==(1u<<es.size())-1)return true;
    for(unsigned i=0;i<es.size();++i){
        if(mask&(1u<<i))continue;
        const auto& e=es[i]; bool ready=true;
        for(unsigned j=0;j<es.size();++j)if(!(mask&(1u<<j))&&es[j].end<e.begin)ready=false;
        if(!ready)continue;
        State t=s; bool expected=false;
        if(e.kind==0){
            unsigned occupied=0;for(bool b:s.live)occupied+=b;
            expected=occupied<3&&!s.live[e.who];
            for(unsigned p=0;p<3;++p)expected=expected&&e.req[p]<=cap[p]-s.used[p];
            if(expected){t.live[e.who]=true;for(unsigned p=0;p<3;++p)t.used[p]+=e.req[p];}
        }else{
            expected=s.live[e.who];
            if(expected){t.live[e.who]=false;for(unsigned p=0;p<3;++p)t.used[p]-=e.req[p];}
        }
        if(expected==e.ok&&search(es,cap,mask|(1u<<i),t))return true;
    }
    return false;
}
int main(){
    // Nonvacuity: impossible capacity history and a real-time-order violation.
    need(!search({{0,0,1,4,true,{0,0,2}},{1,0,2,3,true,{0,0,2}}},{3,3,3},0,{}));
    need(!search({{0,1,1,2,true,{1,0,0}},{0,0,3,4,true,{1,0,0}}},{3,3,3},0,{}));
    unsigned calls=0,admit=0,refund=0,denied=0;
    constexpr unsigned rounds=512;
    for(unsigned r=0;r<rounds;++r){
        C cap={1+r%4,1+(r/4)%4,1+(r/16)%4}; L l(cap);
        std::array<std::array<Event,3>,4> record{};
        std::array<unsigned,4> count{};
        std::atomic<unsigned> clock{0}; std::barrier sync(4);
        std::vector<std::thread> threads;
        for(unsigned i=0;i<4;++i)threads.emplace_back([&,i]{
            C req={(r+i)%3,(r/3+i*2)%3,(r/7+i)%3};
            // Every fourth round isolates the third capacity or slot bound.
            if(r%4==0)req={0,0,1};
            if(r%4==1)req={0,0,0};
            sync.arrive_and_wait();
            auto& e=record[i][0]; e={i,0,++clock,0,false,req};
            auto receipt=l.reserve({req[0],req[1],req[2]}); e.ok=receipt.has_value();e.end=++clock;count[i]=1;
            if(r%2==0)sync.arrive_and_wait();
            if(receipt){for(unsigned k=1;k<3;++k){auto& f=record[i][k];f={i,1,++clock,0,false,req};f.ok=l.acknowledge_reclaim(*receipt);f.end=++clock;++count[i];}}
        });
        for(auto& t:threads)t.join();
        std::vector<Event> es;
        for(unsigned i=0;i<4;++i)for(unsigned j=0;j<count[i];++j){auto e=record[i][j];es.push_back(e);++calls;if(e.kind==0&&e.ok)++admit;else if(e.kind==1&&e.ok)++refund;else ++denied;}
        need(search(es,cap,0,{}));need(l.used()==C{0,0,0});
    }
    need(admit==refund&&admit>0&&denied>0);
    std::cout<<"THREE_POOL_HISTORY_PASS rounds="<<rounds<<" calls="<<calls<<" admissions="<<admit<<" refunds="<<refund<<" denials="<<denied<<" oracle_controls=2\n";
}
