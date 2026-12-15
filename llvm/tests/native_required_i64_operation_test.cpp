#include "oreslang/runtime/NativeRequiredI64Operation.hpp"
#include <cassert>
#include <iostream>
#include <thread>
#include <type_traits>
using namespace oreslang::runtime;
using C = NativeSelectableI64Channel<1, 4>;
using Scope = NativeRequiredOperationScope<2>;
using O = Scope::Outcome;
using R = NativeRequiredI64Operation<C,true,RequiredI64Mode::Value,2>;
using J = NativeRequiredI64Operation<C,true,RequiredI64Mode::Join,2>;
using W = NativeRequiredI64Operation<C,false,RequiredI64Mode::Discard,2>;
using D = NativeRequiredI64Operation<C,true,RequiredI64Mode::Discard,2>;
template<class T, class = void> struct HasValue : std::false_type {};
template<class T> struct HasValue<T,std::void_t<decltype(std::declval<T>().value())>> : std::true_type {};
static_assert(HasValue<R>::value && !HasValue<J>::value && !HasValue<D>::value && !HasValue<W>::value);
int main() {
    {
        Scope s; C c; R r(s,c); assert(!r.value()); assert(r.turn()); assert(!r.needs_turn());
        assert(c.try_write(42)); assert(r.needs_turn()); s.seal();
        assert(r.turn() && r.retired() && r.value()==42 && s.snapshot().drained);
        assert(c.pending_readers()==0 && !r.turn());
    }
    {
        Scope s; C c; assert(c.try_write(11)); W w(s,c,42); assert(w.turn()); assert(!w.needs_turn());
        assert(c.try_read()==11); assert(w.turn() && w.outcome()==O::Ok && w.retired());
        assert(c.try_read()==42); s.seal(); assert(s.snapshot().drained);
    }
    {
        Scope s; C c; J j(s,c); j.turn(); c.close(); j.turn(); assert(j.outcome()==O::Fault && j.retired());
        W w(s,c,1); w.turn(); assert(w.outcome()==O::Fault && w.retired()); s.seal(); assert(s.snapshot().faults==2);
    }
    {
        Scope s; C c; assert(c.try_write(7)); R r(s,c); s.request_cancel();
        assert(r.turn() && r.outcome()==O::Cancelled && !r.value() && r.retired());
        assert(c.try_read()==7 && s.snapshot().drained);
    }
    {
        Scope s; C c; assert(c.try_write(42)); R r(s,c);
        auto sub=c.subscribe_writable([&](const C::Subscription&){
            assert(r.outcome()==O::Ok && !r.retired() && !r.value());
            assert(s.request_cancel() && !s.snapshot().drained && !r.turn());
        });
        assert(r.turn() && r.value()==42 && r.retired() && s.snapshot().drained); sub.close();
    }
    {
        Scope s; C c; {D r(s,c); r.turn(); assert(c.pending_readers()==1);} s.seal();
        assert(c.pending_readers()==0 && s.snapshot().drained && s.snapshot().faults==1);
    }
    {
        Scope s; C c; auto parent=s.admit(); assert(parent); s.seal();
        R r(*parent,c); assert(s.snapshot().pending==2); assert(!s.admit());
        try { W denied(*parent,c,7); assert(false); } catch(const std::overflow_error&) {}
        assert(parent->settle(O::Ok)&&parent->retire()); assert(!s.snapshot().drained);
        try { W denied(*parent,c,7); assert(false); } catch(const std::overflow_error&) {}
        assert(c.try_write(42)); assert(r.turn()&&r.retired()&&r.value()==42);
        assert(s.snapshot().drained);
    }
    {
        Scope s; C c; auto parent=s.admit(); assert(parent); s.seal();
        W w(*parent,c,42); assert(s.request_cancel());
        try { R denied(*parent,c); assert(false); } catch(const std::overflow_error&) {}
        assert(w.turn()&&w.retired()&&w.outcome()==O::Cancelled);
        assert(!c.try_read()); assert(parent->settle(O::Cancelled)&&parent->retire());
        assert(s.snapshot().drained);
    }
    for(int i=0;i<100;++i) {
        Scope s; C c; R r(s,c); W w(s,c,i); s.seal();
        std::thread t([&]{while(!c.try_write(-1))std::this_thread::yield();});
        // The concurrent producer may win first. Drain either order, then
        // check both distinct committed values and retirement.
        while(!r.retired()){if(!r.turn())std::this_thread::yield();}
        t.join(); // w has not been driven yet, so producer necessarily wins.
        assert(r.value()==-1);
        while(!w.retired()){if(!w.turn())std::this_thread::yield();}
        assert(c.try_read()==i && s.snapshot().drained);
    }
    std::cout << "native one-shot: 100 concurrent histories passed\n";
}
