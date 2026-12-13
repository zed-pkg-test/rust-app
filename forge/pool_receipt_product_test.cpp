#include "PoolRetirementRegistryV1.hpp"
#include <array>
#include <iostream>
#include <string>
using namespace atto::host;
using Registry=PoolRetirementRegistryV1;
static void check(bool ok){if(!ok)throw std::runtime_error("receipt product invariant");}
int main(){
    unsigned histories=0,leases=0,receipts=0,quarantine=0;
    std::array<unsigned,6> order{0,1,2,3,4,5};
    do {
        for(unsigned mask=0;mask<16;++mask){
            Registry r(2,32,5,32,2),peer(1,8,1,8,1);
            auto a=r.register_pool(3,8),b=r.register_pool(1,8);auto h=r.begin_handler();
            auto old=r.enroll_physical().value();check(r.settle_physical(old));
            std::array<Registry::PhysicalTicket,2> tickets{r.enroll_physical().value(),r.enroll_physical().value()};
            auto foreign=peer.enroll_physical().value();
            check(!r.enroll_physical()&&!r.settle_physical(old)&&!r.settle_physical(foreign));
            std::array<std::unique_ptr<Registry::Work>,4> work;
            for(unsigned i=0;i<4;++i){work[i]=r.launch(i<3?a:b,h);work[i]->run([i](auto& v){v[0]=static_cast<std::uint8_t>(i+1);});}
            r.close();r.finish_handler(h);peer.close();
            const unsigned cancelled=mask%2;check(r.cancel_physical(tickets[cancelled])&&!r.cancel_physical(tickets[cancelled]));
            check(!r.enroll_physical());unsigned live=4,driver=2,cancel_debt=1;
            std::array<unsigned,2> pool_left{3,1};
            for(unsigned event:order){
                check(!r.try_retire());auto s=r.snapshot();
                check(!s.retired&&!s.debt.retired&&s.debt.used_bytes==8*live);
                check(s.physical_live+s.physical_cancelled==driver&&s.physical_cancelled==cancel_debt);
                for(unsigned j=0;j<2;++j)check(s.pools[j].leased==pool_left[j]&&s.pools[j].storage_bytes==(pool_left[j]?(j?8u:24u):0u));
                if(event<4){
                    bool fail=(mask&(1u<<event))!=0;
                    auto result=work[event]->settle([&](auto& v,auto error){
                        check(!error&&v[0]==event+1&&!r.try_retire());
                        if(fail)throw std::invalid_argument("callback fault");
                    });
                    check(bool(result)==fail);
                    if(result){try{std::rethrow_exception(result);}catch(const std::invalid_argument& e){check(std::string(e.what())=="callback fault");}}
                    --live;--pool_left[event<3?0:1];++leases;
                }else{
                    const unsigned i=event-4;
                    // Trusted driver-return witness: abstract, no actual descriptor here.
                    check(r.settle_physical(tickets[i])&&!r.settle_physical(tickets[i]));
                    --driver;if(i==cancelled)--cancel_debt;++receipts;
                }
                check(r.try_retire()==(live==0&&driver==0));
                check(!peer.try_retire());
            }
            check(r.snapshot().retired&&peer.settle_physical(foreign)&&peer.try_retire());++histories;
        }
    }while(std::next_permutation(order.begin(),order.end()));
    for(unsigned i=0;i<64;++i){
        Registry r(1,16,3,16,2);auto p=r.register_pool(2,8);auto h=r.begin_handler();
        auto t=r.enroll_physical().value(),u=r.enroll_physical().value();
        auto a=r.launch(p,h),b=r.launch(p,h);r.close();r.finish_handler(h);
        if(i&1)check(r.cancel_physical(t));
        check(r.quarantine_physical(t)&&!r.settle_physical(t)&&!r.settle_physical(u));
        for(auto* w:{a.get(),b.get()}){w->run([](auto& v){v[0]=7;});check(!w->settle([](auto& v,auto e){check(!e&&v[0]==7);}));}
        check(!r.try_retire());auto s=r.snapshot();
        check(s.pools[0].storage_bytes==0&&s.debt.used_bytes==0&&!s.debt.retired&&!s.retired&&s.physical_failed&&s.physical_quarantine==1&&s.physical_live==1);++quarantine;
    }
    check(histories==11520&&leases==46080&&receipts==23040&&quarantine==64);
    std::cout<<"NATIVE_RECEIPT_PRODUCT_PASS histories=11520 leases=46080 receipts=23040 quarantine=64\n";
}
