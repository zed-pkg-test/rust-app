#include "PoolRetirementRegistryV1.hpp"
#include <array>
#include <iostream>
using namespace atto::host;
using Registry=PoolRetirementRegistryV1;
static void check(bool ok){if(!ok)throw std::runtime_error("multi-lease invariant");}
template<class F> static void deny(F f){try{f();}catch(const std::logic_error&){return;}throw std::runtime_error("expected denial");}
int main(){
    unsigned cases=0,settlements=0,abandoned=0;
    std::array<unsigned,4> order{0,1,2,3};
    do {
        for(unsigned mask=0;mask<16;++mask){
            Registry r(3,32,5,32);auto p=r.register_pool(3,8),q=r.register_pool(1,8);
            auto h=r.begin_handler();std::array<std::unique_ptr<Registry::Work>,4> w;
            for(unsigned i=0;i<4;++i){w[i]=r.launch(i<3?p:q,h);w[i]->run([i](auto& b){b[0]=static_cast<std::uint8_t>(i+1);});}
            deny([&]{r.launch(p,h);});check(r.close());r.finish_handler(h);
            std::array<unsigned,2> left{3,1};unsigned live=4;
            for(unsigned i:order){
                check(!r.try_retire());auto s=r.snapshot();
                check(s.debt.used_bytes==8*live&&s.pools[0].leased==left[0]&&s.pools[1].leased==left[1]);
                check(s.pools[0].storage_bytes==(left[0]?24u:0u)&&s.pools[1].storage_bytes==(left[1]?8u:0u));
                const bool fail=(mask&(1u<<i))!=0;
                auto error=w[i]->settle([&](auto& b,auto e){
                    check(!e&&b[0]==i+1&&!r.try_retire());
                    if(fail)throw std::invalid_argument("callback fault");
                });
                check(bool(error)==fail);
                if(error){try{std::rethrow_exception(error);}catch(const std::invalid_argument& e){check(std::string(e.what())=="callback fault");}}
                --left[i<3?0:1];--live;++settlements;
            }
            check(r.try_retire()&&r.snapshot().debt.used_bytes==0);++cases;
        }
    }while(std::next_permutation(order.begin(),order.end()));
    for(unsigned i=0;i<64;++i){
        Registry r(1,16,3,16);auto p=r.register_pool(2,8);auto h=r.begin_handler();
        auto a=r.launch(p,h),b=r.launch(p,h);a.reset();r.close();r.finish_handler(h);
        check(!r.try_retire()&&r.snapshot().pools[0].leased==1);
        b->run([](auto& v){v[0]=9;});check(!b->settle([](auto& v,auto e){check(!e&&v[0]==9);}));
        check(!r.try_retire());auto s=r.snapshot();check(s.pools[0].storage_bytes==0&&s.pools[0].leased==0&&s.debt.used_bytes==8&&!s.retired);++abandoned;
    }
    check(cases==384&&settlements==1536&&abandoned==64);
    std::cout<<"MULTI_LEASE_PASS cases=384 settlements=1536 abandoned=64\n";
}
