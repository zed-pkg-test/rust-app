#include "PoolRetirementRegistryV1.hpp"
#include <array>
#include <chrono>
#include <future>
#include <iostream>
#include <thread>
#include <optional>
#include <new>
using namespace atto::host;
using Registry=PoolRetirementRegistryV1;
static void check(bool b){if(!b)throw std::logic_error("registry invariant");}
template<class F> static void deny(F&& f){try{f();}catch(const std::logic_error&){return;}throw std::logic_error("expected denial");}
static void finish(Registry::Work& w){w.run([](auto& b){b[0]=42;});check(!w.settle([](auto& b,auto e){check(!e&&b[0]==42);}));}
int main(){
    int cases=0,completions=0,races=0;
    for(int mode=0;mode<16;mode++)for(int repeat=0;repeat<4;repeat++){
        Registry r(3,24,8,16),peer(3,24,8,16);
        auto p=r.register_pool(1,8),q=r.register_pool(1,8);r.register_pool(1,8);
        auto h=r.begin_handler(),ph=peer.begin_handler();auto foreign=peer.register_pool(1,8);
        deny([&]{r.launch(foreign,h);});deny([&]{r.launch(p,ph);});deny([&]{r.register_pool(1,1);});
        std::array<std::unique_ptr<Registry::Work>,2> work{r.launch(p,h),r.launch(q,h)};
        check(!r.try_retire());check(r.close()&&!r.close());
        deny([&]{r.begin_handler();});deny([&]{r.launch(p,h);});deny([&]{r.register_pool(1,1);});
        check(work[(mode>>3)&1]->request_cancel());check(!work[(mode>>3)&1]->request_cancel());
        check(!r.try_retire());auto s=r.snapshot();check(s.pools[0].storage_bytes==8&&s.pools[1].storage_bytes==8&&s.pools[2].storage_bytes==0);
        for(int turn=0;turn<2;turn++){
            const int i=(mode&1)?1-turn:turn;auto& w=*work[i];
            w.run([&](auto& b){b[0]=static_cast<std::uint8_t>(17+i);});
            std::promise<void> entered,release;auto entry=entered.get_future();auto hold=release.get_future();
            const bool fail=(mode&(2<<i))!=0;
            auto result=std::async(std::launch::async,[&]{return w.settle([&](auto& b,auto e){
                entered.set_value();hold.wait();check(!e&&b[0]==17+i);if(fail)throw std::runtime_error("injected");
            });});
            if(entry.wait_for(std::chrono::seconds(5))!=std::future_status::ready){release.set_value();result.wait();throw std::runtime_error("callback admission timed out");}
            try{
                check(!r.try_retire());auto held=r.snapshot();check(held.pools[i].leased==1&&held.pools[i].storage_bytes==8&&held.debt.used_bytes>=8);
                deny([&]{w.settle([](auto&,auto){});});
            }catch(...){release.set_value();result.wait();throw;}
            release.set_value();auto failure=result.get();check(static_cast<bool>(failure)==fail);
            if(failure){try{std::rethrow_exception(failure);}catch(const std::runtime_error& e){check(std::string(e.what())=="injected");}}
            completions++;
        }
        check(!r.try_retire());s=r.snapshot();check(s.debt.used_bytes==0&&s.debt.handlers==1);
        for(const auto& pool:s.pools)check(pool.storage_bytes==0);
        r.finish_handler(h);check(r.try_retire()&&r.try_retire());check(!peer.snapshot().retired);
        peer.finish_handler(ph);peer.close();check(peer.try_retire());cases++;
    }
    // Simultaneous register/launch/close. Only admission before close is legal.
    for(int i=0;i<128;i++){
        Registry r(2,16,4,8);auto p=r.register_pool(1,8);auto h=r.begin_handler();
        std::promise<void> go;auto start=go.get_future().share();
        auto reg=std::async(std::launch::async,[&]{start.wait();try{r.register_pool(1,8);return true;}catch(const std::logic_error&){return false;}});
        auto launch=std::async(std::launch::async,[&]{start.wait();try{return r.launch(p,h);}catch(const std::logic_error&){return std::unique_ptr<Registry::Work>{};}});
        auto close=std::async(std::launch::async,[&]{start.wait();return r.close();});go.set_value();
        const bool registered=reg.get();auto work=launch.get();check(close.get());
        check(r.snapshot().pools.size()==(registered?2u:1u));check(!r.try_retire());
        deny([&]{r.register_pool(1,1);});deny([&]{r.launch(p,h);});
        if(work)finish(*work);
        r.finish_handler(h);check(r.try_retire());races++;
    }
    {Registry r(3,24,4,16);try{r.register_pool(2,13);throw std::runtime_error("budget not enforced");}catch(const std::invalid_argument&){}
     check(r.snapshot().reserved_bytes==0);r.register_pool(2,12);r.close();check(r.try_retire());}
    // Sealed registry with spare capacity must never admit another pool.
    {Registry r(2,24,4,24);r.register_pool(1,8);r.close();
     deny([&]{r.register_pool(1,8);});check(r.try_retire());
     deny([&]{r.register_pool(1,8);});check(r.snapshot().pools.size()==1&&r.snapshot().reserved_bytes==8);}
    // Work outlives registry wrapper safely: shared ledger + physical lease.
    {std::unique_ptr<Registry::Work> work;{Registry r(1,8,2,8);auto p=r.register_pool(1,8);auto h=r.begin_handler();work=r.launch(p,h);r.finish_handler(h);r.close();}finish(*work);}
    // Abandoned work returns the physical slot, but outstanding debt blocks retirement.
    {Registry r(1,8,2,8);auto p=r.register_pool(1,8);auto h=r.begin_handler();r.launch(p,h).reset();r.finish_handler(h);r.close();check(!r.try_retire());check(r.snapshot().debt.used_bytes==8);}
    // Reconstruct at the same address: a retained old pool token is not authority.
    {alignas(Registry) unsigned char storage[sizeof(Registry)];auto* a=new(storage) Registry(1,8,2,8);auto stale=a->register_pool(1,8);a->~Registry();
     auto* b=new(storage) Registry(1,8,2,8);b->register_pool(1,8);auto h=b->begin_handler();deny([&]{b->launch(stale,h);});b->finish_handler(h);b->close();check(b->try_retire());b->~Registry();}
    // Deterministic former split-tail witness: a captured worker exception
    // has a user-defined destructor. Pause that destruction outside the
    // registry gate, before physical storage return and logical refund.
    {Registry r(1,8,2,8);auto p=r.register_pool(1,8);auto h=r.begin_handler();auto w=r.launch(p,h);
     r.finish_handler(h);r.close();
     std::promise<void> entered,resume;auto seen=entered.get_future();auto hold=resume.get_future();
     w->run([&](auto&){throw std::shared_ptr<int>(new int(42),[&](int* value){
         delete value;entered.set_value();hold.wait();
     });});
     auto settled=std::async(std::launch::async,[&]{return w->settle([](auto&,auto error){check(bool(error));});});
     if(seen.wait_for(std::chrono::seconds(5))!=std::future_status::ready){resume.set_value();settled.wait();throw std::runtime_error("exception destruction was not reached");}
     try{check(!r.try_retire());const auto s=r.snapshot();check(s.pools[0].storage_bytes==8&&s.pools[0].leased==1&&s.debt.used_bytes==8);}
     catch(...){resume.set_value();settled.wait();throw;}
     resume.set_value();check(!settled.get());check(r.try_retire());}
    std::cout<<"NATIVE_SETTLEMENT_TAIL_PASS deterministic_exception_destruction=1\n";
    check(cases==64&&completions==128&&races==128);
    std::cout<<"NATIVE_MULTIPOOL_PASS cases=64 completions=128 admission_races=128 lifetime=1 abandoned=1 aba=1\n";
}
