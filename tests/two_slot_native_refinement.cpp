#include "MultiPoolReservationLedgerV1.hpp"
#include <array>
#include <cstdlib>
#include <iostream>
#include <optional>
#include <vector>
using L = atto_multi_pool_v1::Ledger<2,2>;
static void need(bool b) { if (!b) std::abort(); }
struct Ref {
    struct Slot { unsigned gen=1; bool live=false; unsigned a=0,b=0; };
    struct Token { unsigned slot, gen; };
    std::array<Slot,2> s{};
    L::Counts totals() const { return {s[0].a+s[1].a,s[0].b+s[1].b}; }
    std::optional<Token> reserve(unsigned a,unsigned b,bool selected) {
        auto u=totals();
        if (!selected || u[0]+a>2 || u[1]+b>3) return {};
        for (unsigned i=0;i<2;++i) if (!s[i].live && s[i].gen<3) {
            s[i].live=true; s[i].a=a; s[i].b=b; return Token{i,s[i].gen};
        }
        return {};
    }
    bool refund(Token t) {
        auto& x=s[t.slot];
        if (!x.live || x.gen!=t.gen) return false;
        x={x.gen+1,false,0,0}; return true;
    }
};
int main() {
    constexpr unsigned histories=262144, depth=6;
    unsigned long long steps=0, reserves=0, refunds=0, rejected=0, foreign=0, retired=0;
    for (unsigned h=0;h<histories;++h) {
        L l({2,3}), other({2,3}); Ref ref;
        auto f=other.reserve({1,1}); need(f.has_value());
        std::vector<L::Receipt> native; std::vector<Ref::Token> tokens;
        unsigned v=h;
        for (unsigned d=0;d<depth;++d,v/=8) {
            unsigned op=v%8;
            if (op<4) {
                constexpr unsigned a[]={1,0,2,0}, b[]={0,2,3,0};
                auto expected=ref.reserve(a[op],b[op],op!=3);
                L::Request req{};
                if (op!=3) req={a[op],b[op]};
                auto got=l.reserve(req); need(bool(got)==bool(expected));
                if (got) {native.push_back(std::move(*got));tokens.push_back(*expected);++reserves;}
                else ++rejected;
            } else {
                unsigned i=op-4;
                if(i<tokens.size()) {
                    bool e=ref.refund(tokens[i]); need(l.acknowledge_reclaim(native[i])==e);
                    if(e) ++refunds; else ++rejected;
                } else ++rejected;
            }
            need(!l.acknowledge_reclaim(*f)); ++foreign;
            need(l.used()==ref.totals()); ++steps;
            if(ref.s[0].gen==3 || ref.s[1].gen==3) ++retired;
        }
        // Every remaining live reservation must be reclaimable.
        for(unsigned i=0;i<tokens.size();++i) need(l.acknowledge_reclaim(native[i])==ref.refund(tokens[i]));
        need(l.used()==L::Counts{0,0}); need(other.acknowledge_reclaim(*f));
    }
    need(steps==histories*depth && retired>0);
    std::cout<<"TWO_SLOT_NATIVE_PASS histories="<<histories<<" steps="<<steps<<" reserves="<<reserves<<" refunds="<<refunds<<" rejected_or_absent="<<rejected<<" foreign_denials="<<foreign<<" retired_observations="<<retired<<'\n';
}
