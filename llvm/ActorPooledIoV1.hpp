#pragma once
#include "ActorRetirementLedgerV1.hpp"
#include <algorithm>
#include <atomic>
#include <exception>

namespace atto::host {
// Fixed-size slots allocated at construction. Trusted synchronous views only:
// neither worker nor callback may retain a pointer after returning.
class ActorIoBufferPoolV1 final {
    struct State {
        const std::size_t extent;
        std::vector<std::uint8_t> storage;
        std::vector<std::size_t> free;
        std::size_t available;
        bool closed=false;
        std::shared_ptr<const void> retirement_owner;
        bool mixed_owners=false;
        mutable std::mutex mutex;
        State(std::size_t slots,std::size_t bytes)
            : extent(bytes),storage(slots*bytes),free(slots),available(slots) {
            for(std::size_t i=0;i<slots;++i)free[i]=slots-1-i;
        }
    };
    class Lease {
        friend class ActorIoBufferPoolV1;
        friend class ActorPooledIoV1;
        std::shared_ptr<State> state_;
        std::size_t index_;
        Lease(std::shared_ptr<State> state,std::size_t index) noexcept
            : state_(std::move(state)),index_(index) {}
        std::uint8_t* data() const noexcept {return state_->storage.data()+index_*state_->extent;}
        std::size_t size() const noexcept {return state_->extent;}
        void release() noexcept {
            if(!state_)return;
            // Exclusive lease: clear before publishing the slot as available.
            std::fill_n(data(),size(),std::uint8_t{0});
            {
                std::lock_guard<std::mutex> lock(state_->mutex);
                state_->free[state_->available++]=index_;
            }
            state_.reset();
        }
    public:
        Lease(const Lease&)=delete;
        Lease& operator=(const Lease&)=delete;
        Lease(Lease&&)=default;
        ~Lease(){release();}
    };
    friend class ActorPooledIoV1;
    static std::shared_ptr<State> make_state(std::size_t slots,std::size_t extent){
        if(!slots||slots>4096||!extent||extent>std::numeric_limits<std::size_t>::max()/slots)
            throw std::invalid_argument("pool bounds");
        return std::make_shared<State>(slots,extent);
    }
    Lease acquire(){
        std::lock_guard<std::mutex> lock(state_->mutex);
        if(state_->closed)throw std::logic_error("pool closed");
        if(!state_->available)throw std::logic_error("pool full");
        return Lease(state_,state_->free[--state_->available]);
    }
    // Bind only after successful ticket admission while a physical slot is held.
    // Retain the opaque identity token, not a possibly reused ledger address.
    void associate(const ActorRetirementLedgerV1& ledger){
        std::lock_guard<std::mutex> lock(state_->mutex);
        if(state_->mixed_owners)return;
        if(!state_->retirement_owner)state_->retirement_owner=ledger.owner_;
        else if(state_->retirement_owner!=ledger.owner_){state_->mixed_owners=true;state_->retirement_owner.reset();}
    }
    const std::shared_ptr<State> state_;
public:
    ActorIoBufferPoolV1(std::size_t slots,std::size_t extent):state_(make_state(slots,extent)){}
    ActorIoBufferPoolV1(const ActorIoBufferPoolV1&)=delete;
    ActorIoBufferPoolV1& operator=(const ActorIoBufferPoolV1&)=delete;
    // Independent pool admission fence; not an actor-retirement receipt.
    void close() {
        std::lock_guard<std::mutex> lock(state_->mutex);state_->closed=true;
    }
    struct DrainStatus {
        std::size_t capacity, available, leased;
        bool closed;
        bool drained() const noexcept {return closed&&leased==0;}
    };
    DrainStatus drain_status() const {
        std::lock_guard<std::mutex> lock(state_->mutex);
        return {state_->free.size(),state_->available,state_->free.size()-state_->available,state_->closed};
    }
    // Pool-level physical storage accounting, not a joint ledger snapshot.
    // Available storage is reusable, not deallocated heap memory.
    struct Snapshot {std::size_t capacity,extent,available,leased,storage_bytes;bool closed; bool drained() const noexcept {return closed&&leased==0;}};
    Snapshot snapshot() const {
        std::lock_guard<std::mutex> lock(state_->mutex);
        const auto capacity=state_->free.size();
        return {capacity,state_->extent,state_->available,capacity-state_->available,state_->storage.size(),state_->closed};
    }
    // Shutdown-only reclamation. All leases must have returned, and close
    // makes that observation stable. Keep logical capacity for diagnostics.
    // This releases the vector allocation, not necessarily allocator OS pages.
    bool release_storage() {
        std::lock_guard<std::mutex> lock(state_->mutex);
        if(!state_->closed||state_->available!=state_->free.size())return false;
        std::vector<std::uint8_t>().swap(state_->storage);
        return true;
    }
    // Exact unique association is necessary, not sufficient: all other scheduler
    // and resource fences remain required. Storage release is irreversible.
    bool try_retire_after_storage_release(ActorRetirementLedgerV1& ledger) const {
        {
            std::lock_guard<std::mutex> lock(state_->mutex);
            if(!state_->storage.empty()||state_->mixed_owners||!state_->retirement_owner||
               state_->retirement_owner!=ledger.owner_)return false;
        }
        return ledger.try_retire();
    }
    std::size_t available() const {
        std::lock_guard<std::mutex> lock(state_->mutex);return state_->available;
    }
};

// Host bridge owns the lease through both worker and callback. Keep this object
// and the ledger alive until calls return; abandoned work fails ledger closed.
class ActorPooledIoV1 final {
    using Ledger=ActorRetirementLedgerV1;
    enum class Stage { Ready, Running, Callback, Settling, Settled };
public:
    class View {
        friend class ActorPooledIoV1;
        std::uint8_t* const data_;
        const std::size_t size_;
        View(std::uint8_t* data,std::size_t size):data_(data),size_(size){}
    public:
        View(const View&)=delete;
        View& operator=(const View&)=delete;
        std::size_t size() const noexcept {return size_;}
        std::uint8_t* data() const noexcept {return data_;}
        std::uint8_t& operator[](std::size_t i) const {
            if(i>=size_)throw std::out_of_range("pool extent");
            return data_[i];
        }
    };
    ActorPooledIoV1(ActorIoBufferPoolV1& pool,Ledger& ledger,const Ledger::Ticket& handler)
        : ledger_(ledger),lease_(pool.acquire()),ticket_(ledger.launch_io(handler,lease_.size())){pool.associate(ledger);}
    ActorPooledIoV1(const ActorPooledIoV1&)=delete;
    ActorPooledIoV1& operator=(const ActorPooledIoV1&)=delete;
    bool request_cancel(){return ledger_.request_cancel(ticket_);}
    template<class Operation> void run(Operation&& operation){
        claim(Stage::Ready,Stage::Running);
        View view(lease_.data(),lease_.size());
        try{std::forward<Operation>(operation)(view);}catch(...){error_=std::current_exception();}
        ledger_.complete_io(ticket_);
        stage_.store(Stage::Callback);
    }
    void fail_submission(std::exception_ptr error){
        if(!error)throw std::invalid_argument("submission error required");
        run([&](auto&){std::rethrow_exception(error);});
    }
    template<class Callback> std::exception_ptr settle(Callback&& callback){
        return settle_with_tail_gate(std::forward<Callback>(callback), nullptr);
    }
private:
    friend class PoolRetirementRegistryV1;
    // Trusted registry gate protects only physical return + logical refund.
    // User callbacks and destruction of captured exceptions precede this gate.
    template<class Callback> std::exception_ptr settle_with_tail_gate(Callback&& callback, std::mutex* gate){
        claim(Stage::Callback,Stage::Settling);
        ledger_.start_callback(ticket_);
        std::exception_ptr failure;
        {
            View view(lease_.data(),lease_.size());
            try{std::forward<Callback>(callback)(view,error_);}catch(...){failure=std::current_exception();}
        }
        // Release physical slot before refunding logical credit. No callback
        // may still be accessing it; no retirement gap exists before refund.
        error_=nullptr;
        std::unique_lock<std::mutex> tail;
        if(gate)tail=std::unique_lock<std::mutex>(*gate);
        lease_.release();
        ledger_.finish_handler(ticket_);
        stage_.store(Stage::Settled);
        return failure;
    }
    void claim(Stage from,Stage to){
        if(!stage_.compare_exchange_strong(from,to))throw std::logic_error("execution stage");
    }
    Ledger& ledger_;
    ActorIoBufferPoolV1::Lease lease_;
    const Ledger::Ticket ticket_;
    std::atomic<Stage> stage_{Stage::Ready};
    std::exception_ptr error_;
};
} // namespace atto::host
