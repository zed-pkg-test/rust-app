#pragma once
#include <cstddef>
#include <cstdint>
#include <limits>
#include <memory>
#include <mutex>
#include <stdexcept>
#include <vector>
#include <utility>

// Trusted host obligation ledger only. Scheduler dispatch and physical I/O
// fencing must be enforced by the caller. No guest authority is implied.
namespace atto::host {
class ActorRetirementLedgerV1 final {
    struct Identity {};
    enum class Stage { Free, Handler, Allocating, Io, IoCancelRequested, Callback };
    struct Slot { std::uint64_t serial=0; Stage stage=Stage::Free; std::size_t bytes=0; };
    friend class ActorIoExecutionV1;
    friend class ActorIoBufferPoolV1;
public:
    class Ticket {
        friend class ActorRetirementLedgerV1;
        std::shared_ptr<const Identity> owner_;
        std::size_t index_;
        std::uint64_t serial_;
        Ticket(std::shared_ptr<const Identity> owner, std::size_t index, std::uint64_t serial) noexcept
            : owner_(std::move(owner)), index_(index), serial_(serial) {}
    public:
        Ticket(const Ticket&)=default;
        Ticket(Ticket&&) noexcept=default;
        Ticket& operator=(const Ticket&)=default;
        Ticket& operator=(Ticket&&) noexcept=default;
    };
    struct Stats {
        std::size_t handlers, io, callbacks;
        bool closing, retired;
    };
    struct IoBudget { std::size_t capacity, used, free; };
    explicit ActorRetirementLedgerV1(std::size_t limit, std::size_t byte_limit=std::numeric_limits<std::size_t>::max())
        : slots_(checked(limit)), free_(limit), available_(limit), owner_(std::make_shared<Identity>()), byte_limit_(byte_limit) {
        for(std::size_t i=0;i<limit;++i) free_[i]=limit-1-i;
    }
    Ticket begin_handler() {
        std::lock_guard<std::mutex> lock(mutex_);
        if(closing_) throw std::logic_error("closing");
        return add(Stage::Handler);
    }
    Ticket launch_io(const Ticket& handler,std::size_t bytes=0) {
        std::lock_guard<std::mutex> lock(mutex_);
        check_io_admission(handler,bytes);
        return add(Stage::Io,bytes);
    }
    // Coherent diagnostic view, not retirement authority. Existing handlers
    // may launch descendants after close; positive debt need not be monotone.
    struct RetirementDebt {
        std::size_t capacity, free, handlers, allocating, io, cancel_requested, callbacks, used_bytes;
        bool closing, retired;
        bool can_retire() const {return closing&&free==capacity&&used_bytes==0;}
    };
    RetirementDebt retirement_debt() const {
        std::lock_guard<std::mutex> lock(mutex_);
        RetirementDebt s{slots_.size(),available_,0,0,0,0,0,used_bytes_,closing_,retired_};
        for(const auto& slot:slots_) switch(slot.stage){
            case Stage::Free: break;
            case Stage::Handler: ++s.handlers;break;
            case Stage::Allocating: ++s.allocating;break;
            case Stage::Io: ++s.io;break;
            case Stage::IoCancelRequested: ++s.cancel_requested;break;
            case Stage::Callback: ++s.callbacks;break;
        }
        return s;
    }
    IoBudget io_budget() const {
        std::lock_guard<std::mutex> lock(mutex_);
        return {byte_limit_,used_bytes_,byte_limit_-used_bytes_};
    }
    // Intent only: retain the obligation until physical completion.
    bool request_cancel(const Ticket& t) {
        std::lock_guard<std::mutex> lock(mutex_);
        auto& slot=require_io(t);
        if(slot.stage==Stage::IoCancelRequested) return false;
        slot.stage=Stage::IoCancelRequested; return true;
    }
    void complete_io(const Ticket& t) {
        std::lock_guard<std::mutex> lock(mutex_);
        require_io(t).stage=Stage::Callback;
    }
    void start_callback(const Ticket& t) {
        std::lock_guard<std::mutex> lock(mutex_);
        require(t,Stage::Callback).stage=Stage::Handler;
    }
    void finish_handler(const Ticket& t) {
        std::lock_guard<std::mutex> lock(mutex_);
        auto& slot=require(t,Stage::Handler);
        used_bytes_-=slot.bytes;
        slot.bytes=0;slot.stage=Stage::Free;
        free_[available_++]=t.index_;
    }
    void close() { std::lock_guard<std::mutex> lock(mutex_); closing_=true; }
    bool try_retire() {
        std::lock_guard<std::mutex> lock(mutex_);
        if(!closing_||available_!=slots_.size()||used_bytes_!=0) return false;
        retired_=true; return true;
    }
    Stats stats() const {
        std::lock_guard<std::mutex> lock(mutex_);
        Stats s{0,0,0,closing_,retired_};
        for(const auto& slot:slots_) {
            if(slot.stage==Stage::Handler)++s.handlers;
            else if(slot.stage==Stage::Allocating||slot.stage==Stage::Io||slot.stage==Stage::IoCancelRequested)++s.io;
            else if(slot.stage==Stage::Callback)++s.callbacks;
        }
        return s;
    }
private:
    static std::size_t checked(std::size_t n) {
        if(n<1||n>4096) throw std::invalid_argument("bounds");
        return n;
    }
    void check_io_admission(const Ticket& handler,std::size_t bytes) {
        require(handler,Stage::Handler);
        if(!available_) throw std::logic_error("full");
        if(bytes>byte_limit_-used_bytes_) throw std::logic_error("byte full");
        if(serial_==std::numeric_limits<std::uint64_t>::max()) throw std::overflow_error("exhausted");
    }
    // Reserve an unpublished identity and charge its bytes before unlocking.
    // Failed allocation refunds the exact reservation; the serial is never reused.
    std::pair<std::vector<std::uint8_t>,Ticket> allocate_io(const Ticket& handler,std::size_t bytes) {
        auto ticket=[&]{
            std::lock_guard<std::mutex> lock(mutex_);
            check_io_admission(handler,bytes);
            return add(Stage::Allocating,bytes);
        }();
        std::vector<std::uint8_t> buffer;
        try { buffer.resize(bytes); }
        catch (...) {
            std::lock_guard<std::mutex> lock(mutex_);
            auto& slot=require(ticket,Stage::Allocating);
            used_bytes_-=slot.bytes;
            slot.bytes=0;slot.stage=Stage::Free;
            free_[available_++]=ticket.index_;
            throw;
        }
        {
            std::lock_guard<std::mutex> lock(mutex_);
            require(ticket,Stage::Allocating).stage=Stage::Io;
        }
        return {std::move(buffer),std::move(ticket)};
    }
    Ticket add(Stage stage,std::size_t bytes=0) {
        if(retired_) throw std::logic_error("retired");
        if(!available_) throw std::logic_error("full");
        if(serial_==std::numeric_limits<std::uint64_t>::max()) throw std::overflow_error("exhausted");
        const auto index=free_[--available_];
        slots_[index]={++serial_,stage,bytes};
        used_bytes_+=bytes;
        return Ticket(owner_,index,serial_);
    }
    Slot& lookup(const Ticket& t) {
        if(t.owner_!=owner_||t.index_>=slots_.size()) throw std::logic_error("obligation");
        auto& slot=slots_[t.index_];
        if(slot.serial!=t.serial_) throw std::logic_error("obligation");
        return slot;
    }
    Slot& require(const Ticket& t,Stage stage) {
        auto& slot=lookup(t);
        if(slot.stage!=stage) throw std::logic_error("obligation");
        return slot;
    }
    Slot& require_io(const Ticket& t) {
        auto& slot=lookup(t);
        if(slot.stage!=Stage::Io&&slot.stage!=Stage::IoCancelRequested) throw std::logic_error("obligation");
        return slot;
    }
    mutable std::mutex mutex_;
    std::vector<Slot> slots_;
    std::vector<std::size_t> free_;
    std::size_t available_;
    const std::shared_ptr<const Identity> owner_;
    const std::size_t byte_limit_;
    std::size_t used_bytes_=0;
    std::uint64_t serial_=0;
    bool closing_=false,retired_=false;
};
} // namespace atto::host
