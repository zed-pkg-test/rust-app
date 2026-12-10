// Standalone fixed-capacity scheduler reference. Not a guest runtime.
#include <array>
#include <cassert>
#include <cstdint>
#include <iostream>
#include <limits>
#include <mutex>
#include <condition_variable>
#include <optional>
#include <thread>
#include <barrier>
#include <atomic>

struct Identity {
    uint64_t descriptor, actor, generation, wait_epoch;
    bool operator==(const Identity&) const = default;
};
struct Ticket {
    uint64_t table;
    size_t slot;
    uint64_t serial;
    Identity identity;
    bool operator==(const Ticket&) const = default;
};
enum class Outcome { pending, admitted, cancelled, failed };
struct Receipt { Ticket ticket; Outcome outcome; uint64_t frame; };

template<size_t N, uint64_t Limit=std::numeric_limits<uint64_t>::max()>
class ReadyTable {
    static_assert(N > 0 && Limit > 0);
    struct Slot {
        uint64_t serial=0, frame=0;
        Identity identity{};
        Outcome outcome=Outcome::pending;
        bool live=false, armed=false, retired=false, queued=false;
    };
    const uint64_t table_;
    std::mutex mutex_;
    std::condition_variable ready_;
    std::array<Slot,N> slots_{};
    std::array<size_t,N> queue_{};
    size_t head_=0, count_=0;
    bool sealed_=false;
    Slot* match(Ticket t) {
        if(t.table!=table_ || t.slot>=N) return nullptr;
        auto& s=slots_[t.slot];
        return s.live && s.serial==t.serial && s.identity==t.identity ? &s : nullptr;
    }
    void publish(size_t i, Slot& s) {
        if(!s.retired || s.outcome==Outcome::pending || s.queued) return;
        assert(count_<N); // each live slot owns one reserved queue credit
        queue_[(head_+count_)%N]=i;
        ++count_; s.queued=true;
        ready_.notify_one();
    }
    bool stopped() const {
        if(!sealed_) return false;
        for(const auto& s:slots_) if(s.live) return false;
        return true;
    }
    std::optional<Receipt> pop_locked() {
        if(!count_) return {};
        auto i=queue_[head_]; head_=(head_+1)%N; --count_;
        auto& s=slots_[i]; assert(s.live && s.queued && s.retired && s.outcome!=Outcome::pending);
        Receipt r{Ticket{table_,i,s.serial,s.identity},s.outcome,s.frame};
        auto serial=s.serial; s=Slot{}; s.serial=serial;
        if(stopped()) ready_.notify_all();
        return r;
    }
public:
    // Trusted runtime supplies a nonzero, never-reused table ID.
    explicit ReadyTable(uint64_t table):table_(table) {}
    std::optional<Ticket> reserve(Identity identity) {
        std::lock_guard lock(mutex_);
        if(!table_ || sealed_ || !identity.descriptor || !identity.actor || !identity.generation || !identity.wait_epoch) return {};
        for(const auto& s:slots_) if(s.live && s.identity==identity) return {};
        for(size_t i=0;i<N;++i) {
            auto& s=slots_[i];
            if(s.live || s.serial==Limit) continue;
            auto serial=s.serial+1;
            s=Slot{}; s.serial=serial; s.identity=identity; s.live=true;
            return Ticket{table_,i,serial,identity};
        }
        return {};
    }
    // Arm before exposing a ticket to a provider. Seal fences new arms.
    bool arm(Ticket t) {
        std::lock_guard lock(mutex_);
        auto* s=match(t);
        if(!s || s->armed || sealed_) return false;
        s->armed=true; return true;
    }
    // Only the unarmed owner may roll back. Never reset the serial.
    bool rollback(Ticket t) {
        std::lock_guard lock(mutex_);
        auto* s=match(t);
        if(!s || s->armed) return false;
        auto serial=s->serial; *s=Slot{}; s->serial=serial;
        if(stopped()) ready_.notify_all();
        return true;
    }
    // Only the channel's authoritative admission owner may settle.
    bool complete(Ticket t, Outcome o) {
        std::lock_guard lock(mutex_);
        auto* s=match(t);
        if(!s || !s->armed || s->outcome!=Outcome::pending ||
           (o!=Outcome::admitted && o!=Outcome::cancelled && o!=Outcome::failed)) return false;
        s->outcome=o; publish(t.slot,*s); return true;
    }
    // Caller must stop all physical frame access before calling retire.
    bool retire(Ticket t, uint64_t frame) {
        std::lock_guard lock(mutex_);
        auto* s=match(t);
        if(!s || !s->armed || s->retired) return false;
        s->frame=frame; s->retired=true; publish(t.slot,*s); return true;
    }
    std::optional<Receipt> dispatch() {
        std::lock_guard lock(mutex_);
        return pop_locked();
    }
    // Idle worker waits atomically on the predicate, including spurious wakes.
    // Null means sealed and drained, never merely temporarily empty.
    std::optional<Receipt> wait_dispatch() {
        std::unique_lock lock(mutex_);
        ready_.wait(lock,[this]{return count_!=0 || stopped();});
        return pop_locked();
    }
    // Admission owner must arbitrate shutdown against actual channel commit
    // before reporting failure. Seal only prevents new reservations here.
    void seal() { std::lock_guard lock(mutex_); sealed_=true; ready_.notify_all(); }
    std::pair<size_t,size_t> accounting() {
        std::lock_guard lock(mutex_);
        size_t live=0,queued=0;
        for(const auto& s:slots_) { live+=s.live; queued+=s.queued; }
        assert(queued==count_ && count_<=live && live<=N);
        return {live,count_};
    }
};
static void boundaries() {
    ReadyTable<2,2> q(1), foreign(2);
    auto a=*q.reserve({1,1,1,1}); auto b=*q.reserve({1,2,1,1});
    auto f=*foreign.reserve(a.identity);
    assert(q.arm(a)); assert(q.arm(b)); assert(foreign.arm(f));
    assert(!foreign.complete(a,Outcome::admitted)); assert(!q.retire(f,0));
    assert(!q.complete(a,static_cast<Outcome>(99)));
    assert(foreign.complete(f,Outcome::cancelled)); assert(foreign.retire(f,0));
    assert(foreign.dispatch()->ticket==f);
    assert(!q.reserve({1,3,1,1})); assert(!q.reserve(a.identity));
    assert(q.complete(a,Outcome::admitted)); assert(!q.dispatch());
    assert(q.retire(b,22)); assert(!q.dispatch());
    assert(q.complete(b,Outcome::cancelled)); assert(q.retire(a,11));
    assert((q.accounting()==std::pair<size_t,size_t>{2,2}));
    assert(q.dispatch()->ticket==b); assert(q.dispatch()->ticket==a); assert(!q.dispatch());
    auto c=*q.reserve(a.identity); assert(c.serial!=a.serial); assert(q.arm(c));
    assert(!q.complete(a,Outcome::failed)); assert(!q.retire(a,0));
    assert(q.retire(c,33)); assert(q.complete(c,Outcome::failed));
    assert(q.dispatch()->frame==33); auto d=*q.reserve(b.identity); assert(q.arm(d));
    q.seal(); assert(!q.reserve({1,4,1,1}));
    assert(q.complete(d,Outcome::admitted)); assert(q.retire(d,44));
    assert(q.dispatch()->outcome==Outcome::admitted);
    assert((q.accounting()==std::pair<size_t,size_t>{0,0}));
    ReadyTable<1,1> exhausted(3); auto t=*exhausted.reserve({1,1,1,1}); assert(exhausted.arm(t));
    assert(exhausted.retire(t,0)); assert(exhausted.complete(t,Outcome::failed));
    assert(exhausted.dispatch()); assert(!exhausted.reserve({1,1,2,1}));
    std::cout<<"BOUNDARIES_PASS\n";
}
static void concurrent() {
    constexpr unsigned rounds=10000;
    ReadyTable<2> q(4); std::barrier sync(4);
    std::array<Ticket,2> tickets{}; std::optional<Ticket> stale;
    std::atomic<unsigned> published{0};
    std::array<std::thread,3> workers;
    for(unsigned w=0;w<3;++w) workers[w]=std::thread([&,w]{
        for(unsigned i=0;i<rounds;++i) {
            sync.arrive_and_wait();
            if(w==0) { for(unsigned k=0;k<2;++k) assert(q.retire(tickets[k],tickets[k].identity.wait_epoch*10+k)); }
            else if(w==1) { for(unsigned k=0;k<2;++k) assert(q.complete(tickets[k],k?Outcome::failed:Outcome::admitted)); }
            else {
                if(stale) { assert(!q.complete(*stale,Outcome::cancelled)); assert(!q.retire(*stale,0)); }
                std::array<bool,2> seen{};
                while(!seen[0] || !seen[1]) {
                    auto r=q.wait_dispatch(); assert(r);
                    auto k=r->ticket.identity.actor-1; assert(k<2 && !seen[k]);
                    assert(r->ticket==tickets[k]); assert(r->frame==r->ticket.identity.wait_epoch*10+k);
                    assert(r->outcome==(k?Outcome::failed:Outcome::admitted));
                    seen[k]=true; ++published;
                }
            }
            sync.arrive_and_wait();
        }
    });
    for(unsigned i=0;i<rounds;++i) {
        for(unsigned k=0;k<2;++k) { tickets[k]=*q.reserve({1,k+1,1,i+1}); assert(q.arm(tickets[k])); }
        assert(!q.reserve({1,3,1,i+1}));
        sync.arrive_and_wait(); sync.arrive_and_wait();
        assert((q.accounting()==std::pair<size_t,size_t>{0,0}));
        stale=tickets[0];
    }
    for(auto& w:workers)w.join();
    assert(published==2*rounds);
    std::cout<<"CONCURRENT_PASS rounds="<<rounds<<" dispatches="<<published<<" saturation_denials="<<rounds<<" stale_denials="<<2*(rounds-1)<<'\n';
}
static void arm_rollback() {
    ReadyTable<1,2> q(5);
    auto a=*q.reserve({1,1,1,1});
    assert(!q.complete(a,Outcome::admitted)); assert(!q.retire(a,0));
    assert(q.rollback(a)); assert(!q.rollback(a));
    auto b=*q.reserve(a.identity); assert(b.serial!=a.serial);
    assert(!q.arm(a)); assert(!q.complete(a,Outcome::failed));
    q.seal(); assert(!q.arm(b)); assert(q.rollback(b));
    assert((q.accounting()==std::pair<size_t,size_t>{0,0}));
    ReadyTable<1> race(6); std::barrier sync(3);
    Ticket t{}; bool armed=false, rolled=false;
    constexpr unsigned rounds=10000;
    std::thread armer([&]{for(unsigned i=0;i<rounds;++i){sync.arrive_and_wait();armed=race.arm(t);sync.arrive_and_wait();}});
    std::thread roller([&]{for(unsigned i=0;i<rounds;++i){sync.arrive_and_wait();rolled=race.rollback(t);sync.arrive_and_wait();}});
    unsigned arm_wins=0, rollback_wins=0;
    for(unsigned i=0;i<rounds;++i){
        t=*race.reserve({1,1,1,i+1});
        sync.arrive_and_wait();sync.arrive_and_wait();
        assert(armed!=rolled);
        if(armed){++arm_wins;assert(!race.rollback(t));assert(race.complete(t,Outcome::failed));assert(race.retire(t,i));assert(race.dispatch()->outcome==Outcome::failed);}
        else {++rollback_wins;assert(!race.complete(t,Outcome::admitted));assert(!race.retire(t,0));}
        assert((race.accounting()==std::pair<size_t,size_t>{0,0}));
    }
    armer.join();roller.join();
    std::cout<<"ARM_ROLLBACK_PASS rounds="<<rounds<<" armed="<<arm_wins<<" rolled="<<rollback_wins<<'\n';
}
static void notification() {
    constexpr unsigned rounds=2000;
    // Already-published work is observed without needing a future signal.
    // Late completions after seal drain before all idle workers exit.
    unsigned total=0;
    for(unsigned i=0;i<rounds;++i){
        ReadyTable<2> q(7); // isolated table lifetime; production IDs never repeat
        auto a=*q.reserve({1,1,1,1}); auto b=*q.reserve({1,2,1,1});
        assert(q.arm(a));
        if(i%2==0){assert(q.complete(a,Outcome::admitted));assert(q.retire(a,123));}
        std::barrier start(3);
        std::atomic<unsigned> delivered{0},exits{0};
        auto worker=[&]{start.arrive_and_wait();while(auto r=q.wait_dispatch()){
            assert(r->ticket==a && r->frame==123 && r->outcome==Outcome::admitted);
            ++delivered;
        } ++exits;};
        std::thread x(worker),y(worker);
        start.arrive_and_wait(); q.seal();
        assert(!q.arm(b));
        if(i%2==1){assert(q.retire(a,123));assert(q.complete(a,Outcome::admitted));}
        assert(q.rollback(b));
        x.join();y.join();
        assert(delivered==1 && exits==2);
        assert((q.accounting()==std::pair<size_t,size_t>{0,0}));
        total+=delivered;
    }
    std::cout<<"NOTIFY_PASS rounds="<<rounds<<" dispatches="<<total<<" worker_exits="<<2*rounds<<'\n';
}
int main(){boundaries();concurrent();arm_rollback();notification();}
