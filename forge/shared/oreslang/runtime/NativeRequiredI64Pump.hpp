#pragma once
#include "NativeRequiredOperationScope.hpp"
#include "NativeSelectableI64Channel.hpp"
#include <atomic>
#include <memory>
#include <optional>
#include <stdexcept>
#include <thread>

namespace oreslang::runtime {
// Trusted owner-driven adapter. The scheduler must arrange owner turns when
// needs_turn() is true, including after scope cancellation. Producer callbacks
// only set an independent wake cell; they never access the pump or guest code.
// Endpoints must outlive the pump; construction, turns and destruction are
// serialized on its owner thread. No OS runner or guest TaskScope integration.
template <class Source, class Sink, std::size_t Limit = 64>
class NativeRequiredI64Pump final {
    using Scope = NativeRequiredOperationScope<Limit>;
    using Outcome = typename Scope::Outcome;
    using Transfer = typename Source::TransferStatus;
    struct Wake { std::atomic<bool> pending{true}; };
    const std::thread::id owner_ = std::this_thread::get_id();
    Source& source_;
    Sink& sink_;
    const std::size_t quantum_;
    std::shared_ptr<Wake> wake_ = std::make_shared<Wake>();
    std::optional<typename Scope::Lease> lease_;
    typename Source::Subscription reader_;
    typename Sink::Subscription writer_;
    std::optional<Outcome> outcome_;
    bool running_ = false;
    bool armed_ = false;

    void check_owner() const {
        if (std::this_thread::get_id() != owner_)
            throw std::logic_error("required pump owner required");
    }
    void finish(Outcome result) {
        if (outcome_) return;
        outcome_ = result;
        reader_.close(); writer_.close();
        wake_.reset();
        if (!lease_->settle(result) || !lease_->retire())
            throw std::logic_error("required pump lease accounting diverged");
    }
    void arm() {
        const std::weak_ptr<Wake> weak = wake_;
        auto notify = [weak](const auto&) noexcept {
            if (auto cell = weak.lock())
                cell->pending.store(true, std::memory_order_release);
        };
        reader_ = source_.subscribe_readable_advisory(notify);
        try { writer_ = sink_.subscribe_writable(notify); }
        catch (...) { reader_.close(); throw; }
        armed_ = true;
    }
public:
    NativeRequiredI64Pump(Scope& scope, Source& source, Sink& sink, std::size_t quantum = 16)
        : source_(source), sink_(sink), quantum_(quantum) {
        if (static_cast<const void*>(&source) == static_cast<const void*>(&sink) ||
            quantum == 0 || quantum > 1024)
            throw std::invalid_argument("invalid required pump endpoints or quantum");
        lease_ = scope.admit();
        if (!lease_) throw std::overflow_error("required pump admission refused");
    }
    // A child uses the exact parent's scope even after root sealing.
    NativeRequiredI64Pump(const typename Scope::Lease& parent, Source& source, Sink& sink, std::size_t quantum = 16)
        : source_(source), sink_(sink), quantum_(quantum) {
        if (static_cast<const void*>(&source) == static_cast<const void*>(&sink) ||
            quantum == 0 || quantum > 1024)
            throw std::invalid_argument("invalid required pump endpoints or quantum");
        lease_ = parent.admit_child();
        if (!lease_) throw std::overflow_error("required child pump admission refused");
    }
    NativeRequiredI64Pump(const NativeRequiredI64Pump&) = delete;
    NativeRequiredI64Pump& operator=(const NativeRequiredI64Pump&) = delete;
    // Dropping an unfinished host descriptor is an error, not successful work.
    ~NativeRequiredI64Pump() { if (!outcome_) finish(Outcome::Fault); }
    std::optional<Outcome> outcome() const { check_owner(); return outcome_; }
    bool needs_turn() const {
        check_owner();
        return !outcome_ && (wake_->pending.load(std::memory_order_acquire) ||
                              lease_->cancellation_requested());
    }
    // Returns true if an owner turn was performed. Cancellation wins before
    // the next attempt once observed; a concurrent request cannot undo commit.
    bool turn() {
        check_owner();
        if (running_ || !needs_turn()) return false;
        running_ = true;
        struct Reset { bool& flag; ~Reset() { flag = false; } } reset{running_};
        try {
            if (auto claim = lease_->claim_cancellation()) {
                finish(Outcome::Cancelled);
                claim->complete();
                return true;
            }
            if (!armed_) arm();
            // Arm before clearing and probing: an earlier wake is covered by
            // the upcoming atomic attempt, a later wake remains pending.
            wake_->pending.exchange(false, std::memory_order_acq_rel);
            for (std::size_t i = 0; i < quantum_; ++i) {
                if (auto claim = lease_->claim_cancellation()) {
                    finish(Outcome::Cancelled);
                    claim->complete();
                    return true;
                }
                typename Source::NotificationBatch from;
                typename Sink::NotificationBatch to;
                const auto result = Source::try_transfer_deferred(source_, sink_, from, to);
                if (result == Transfer::Transferred) {
                    from.dispatch(); to.dispatch();
                    continue;
                }
                if (result == Transfer::SourceEof) finish(Outcome::Ok);
                else if (result == Transfer::DestinationClosed) finish(Outcome::Fault);
                return true;
            }
            wake_->pending.store(true, std::memory_order_release);
        } catch (...) {
            finish(Outcome::Fault);
        }
        return true;
    }
};
} // namespace oreslang::runtime
