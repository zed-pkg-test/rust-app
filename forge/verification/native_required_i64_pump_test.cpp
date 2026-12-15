#include "oreslang/runtime/NativeRequiredI64Pump.hpp"
#include <cassert>
#include <iostream>
#include <thread>
using namespace oreslang::runtime;
using S = NativeSelectableI64Channel<2, 4>;
using D = NativeSelectableI64Channel<1, 3>;
using Scope = NativeRequiredOperationScope<2>;
using Pump = NativeRequiredI64Pump<S,D,2>;
using Outcome = Scope::Outcome;
int main() {
    {
        Scope scope; S source; D sink; Pump p(scope,source,sink,1);
        scope.seal(); assert(p.turn()); assert(!p.needs_turn());
        assert(source.try_write(11)); assert(source.try_write(42));
        assert(p.needs_turn()); assert(p.turn()); assert(p.turn());
        assert(!p.needs_turn()); assert(source.size()==1);
        assert(source.close()); assert(p.turn()); assert(!p.needs_turn());
        assert(sink.try_read()==11); assert(p.turn()); assert(p.turn());
        assert(p.outcome()==Outcome::Ok && scope.snapshot().drained);
        assert(sink.try_read()==42 && !sink.closed());
        assert(source.pending_readers()==0 && sink.pending_writers()==0);
    }
    {
        Scope scope; S source; D sink; Pump p(scope,source,sink);
        assert(p.turn()); assert(!p.needs_turn()); assert(sink.close());
        assert(p.turn()); assert(p.outcome()==Outcome::Fault);
        scope.seal(); assert(scope.snapshot().faults==1 && scope.snapshot().drained);
    }
    {
        Scope scope; S source; D sink; Pump p(scope,source,sink,2);
        assert(source.try_write(11)&&source.try_write(42));
        auto observer=sink.subscribe_readable([&](const D::Subscription&){
            assert(scope.request_cancel()); assert(!p.turn()); assert(!scope.snapshot().drained);
        });
        assert(p.turn()); assert(p.outcome()==Outcome::Cancelled);
        assert(scope.snapshot().drained); assert(sink.try_read()==11); assert(source.try_read()==42);
        observer.close();
    }
    {
        Scope scope; S source; D sink; assert(sink.try_write(3));
        auto a=sink.subscribe_writable([](const D::Subscription&){});
        auto b=sink.subscribe_writable([](const D::Subscription&){});
        auto c=sink.subscribe_writable([](const D::Subscription&){});
        Pump p(scope,source,sink); assert(p.turn()); assert(p.outcome()==Outcome::Fault);
        assert(source.pending_readers()==0); assert(sink.pending_writers()==3);
        scope.seal(); assert(scope.snapshot().drained); a.close(); b.close(); c.close();
    }
    {
        Scope scope; S source; D sink; {Pump p(scope,source,sink); assert(p.turn());}
        scope.seal(); assert(scope.snapshot().drained && scope.snapshot().faults==1);
        assert(source.pending_readers()==0 && sink.pending_writers()==0);
    }
    {
        Scope scope; S source; D sink; auto parent=scope.admit(); assert(parent);
        scope.seal(); Pump p(*parent,source,sink,1);
        assert(scope.snapshot().pending==2); assert(!scope.admit());
        try { Pump denied(*parent,source,sink); assert(false); } catch(const std::overflow_error&) {}
        assert(parent->settle(Outcome::Ok)&&parent->retire()); assert(!scope.snapshot().drained);
        try { Pump denied(*parent,source,sink); assert(false); } catch(const std::overflow_error&) {}
        assert(source.try_write(42)&&source.close()); assert(p.turn()); assert(p.turn());
        assert(p.outcome()==Outcome::Ok&&scope.snapshot().drained); assert(sink.try_read()==42);
    }
    {
        Scope scope; S source; D sink; auto parent=scope.admit(); assert(parent);
        scope.seal(); Pump p(*parent,source,sink); assert(scope.request_cancel());
        try { Pump denied(*parent,source,sink); assert(false); } catch(const std::overflow_error&) {}
        assert(p.turn()&&p.outcome()==Outcome::Cancelled);
        assert(parent->settle(Outcome::Cancelled)&&parent->retire()); assert(scope.snapshot().drained);
    }
    for(int r=0;r<100;++r) {
        Scope scope; S source; D sink; Pump p(scope,source,sink,2); scope.seal();
        std::thread producer([&]{for(int i=0;i<64;++i){while(!source.try_write(i))std::this_thread::yield();}source.close();});
        std::thread consumer([&]{for(int i=0;i<64;++i){std::optional<std::int64_t> value;while(!(value=sink.try_read()))std::this_thread::yield();assert(*value==i);}});
        while(!p.outcome()){if(!p.turn())std::this_thread::yield();}
        producer.join();consumer.join();assert(p.outcome()==Outcome::Ok && scope.snapshot().drained);
        assert(source.pending_readers()==0 && sink.pending_writers()==0);
    }
    std::cout << "native owner pump: 100 concurrent ordered histories, 6400 values passed\n";
}
