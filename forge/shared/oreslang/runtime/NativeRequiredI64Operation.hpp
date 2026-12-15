#pragma once
#include "NativeRequiredOperationScope.hpp"
#include "NativeSelectableI64Channel.hpp"
#include <atomic>
#include <memory>
#include <optional>
#include <stdexcept>
#include <thread>
#include <type_traits>

namespace oreslang::runtime {
enum class RequiredI64Mode { Discard, Join, Value };
namespace detail {
template <RequiredI64Mode Mode> struct RequiredI64Storage {};
template <> struct RequiredI64Storage<RequiredI64Mode::Value> { std::int64_t value = 0; };
}
// Trusted single-owner descriptor; channel and scheduler must outlive it.
// Callback only sets an independent wake cell. The owner observes cancellation
// and executes the next turn; cancellation cannot undo a committed operation.
// No general task, result Future, guest callback or OS scheduler integration.
template <class Channel, bool Read, RequiredI64Mode Mode, std::size_t Limit = 64>
class NativeRequiredI64Operation final : private detail::RequiredI64Storage<Mode> {
    static_assert(Read || Mode != RequiredI64Mode::Value, "write has void payload");
    using Scope = NativeRequiredOperationScope<Limit>;
    using Outcome = typename Scope::Outcome;
    struct Wake { std::atomic<bool> pending{true}; };
    const std::thread::id owner_ = std::this_thread::get_id();
    Channel& channel_;
    const std::int64_t input_;
    std::shared_ptr<Wake> wake_ = std::make_shared<Wake>();
    std::optional<typename Scope::Lease> lease_;
    typename Channel::Subscription subscription_;
    std::optional<Outcome> outcome_;
    bool armed_ = false, running_ = false, retired_ = false;
    void check_owner() const {
        if (std::this_thread::get_id() != owner_) throw std::logic_error("required operation owner required");
    }
    void settle(Outcome result) {
        if (outcome_) return;
        outcome_ = result;
        subscription_.close(); wake_.reset();
        if (!lease_->settle(result)) throw std::logic_error("required operation settlement diverged");
    }
    void retire() {
        if (outcome_ && !retired_) {
            if (!lease_->retire()) throw std::logic_error("required operation retirement diverged");
            retired_ = true;
        }
    }
    void arm() {
        const std::weak_ptr<Wake> weak = wake_;
        auto notify = [weak](const auto&) noexcept {
            if (auto cell = weak.lock()) cell->pending.store(true, std::memory_order_release);
        };
        if constexpr (Read) subscription_ = channel_.subscribe_readable_advisory(notify);
        else subscription_ = channel_.subscribe_writable(notify);
        armed_ = true;
    }
public:
    template <bool R = Read, std::enable_if_t<R, int> = 0>
    NativeRequiredI64Operation(Scope& scope, Channel& channel)
        : channel_(channel), input_(0) {
        lease_ = scope.admit();
        if (!lease_) throw std::overflow_error("required operation admission refused");
    }
    template <bool R = Read, std::enable_if_t<!R, int> = 0>
    NativeRequiredI64Operation(Scope& scope, Channel& channel, std::int64_t input)
        : channel_(channel), input_(input) {
        lease_ = scope.admit();
        if (!lease_) throw std::overflow_error("required operation admission refused");
    }
    // Descendant admission follows the parent's own scope identity. No
    // independent root-scope argument can accidentally grant foreign access.
    template <bool R = Read, std::enable_if_t<R, int> = 0>
    NativeRequiredI64Operation(const typename Scope::Lease& parent, Channel& channel)
        : channel_(channel), input_(0) {
        lease_ = parent.admit_child();
        if (!lease_) throw std::overflow_error("required child operation admission refused");
    }
    template <bool R = Read, std::enable_if_t<!R, int> = 0>
    NativeRequiredI64Operation(const typename Scope::Lease& parent, Channel& channel, std::int64_t input)
        : channel_(channel), input_(input) {
        lease_ = parent.admit_child();
        if (!lease_) throw std::overflow_error("required child operation admission refused");
    }
    NativeRequiredI64Operation(const NativeRequiredI64Operation&) = delete;
    NativeRequiredI64Operation& operator=(const NativeRequiredI64Operation&) = delete;
    ~NativeRequiredI64Operation() { if (!outcome_) settle(Outcome::Fault); retire(); }
    std::optional<Outcome> outcome() const { check_owner(); return outcome_; }
    bool retired() const { check_owner(); return retired_; }
    template <RequiredI64Mode M = Mode, std::enable_if_t<M == RequiredI64Mode::Value && Mode == RequiredI64Mode::Value, int> = 0>
    std::optional<std::int64_t> value() const {
        check_owner();
        if (!retired_ || outcome_ != Outcome::Ok) return std::nullopt;
        return static_cast<const detail::RequiredI64Storage<Mode>&>(*this).value;
    }
    bool needs_turn() const {
        check_owner();
        return !outcome_ && (wake_->pending.load(std::memory_order_acquire) || lease_->cancellation_requested());
    }
    bool turn() {
        check_owner();
        if (running_ || !needs_turn()) return false;
        running_ = true;
        std::optional<typename Scope::CancellationClaim> claim;
        try {
            if (!armed_ && !lease_->cancellation_requested()) arm();
            if (auto next = lease_->claim_cancellation()) claim.emplace(std::move(*next));
            if (claim) {
                settle(Outcome::Cancelled);
            } else {
                wake_->pending.exchange(false, std::memory_order_acq_rel);
                typename Channel::NotificationBatch batch;
                bool committed;
                if constexpr (Read) {
                    typename Channel::ReadResult result;
                    committed = channel_.try_commit_read(subscription_, result, batch);
                    if (committed) {
                        if constexpr (Mode == RequiredI64Mode::Value)
                            static_cast<detail::RequiredI64Storage<Mode>&>(*this).value = result.value;
                        settle(result.status == Channel::ReadStatus::Value ? Outcome::Ok : Outcome::Fault);
                    }
                } else {
                    typename Channel::WriteStatus result;
                    committed = channel_.try_commit_write(subscription_, input_, result, batch);
                    if (committed) settle(result == Channel::WriteStatus::Written ? Outcome::Ok : Outcome::Fault);
                }
                if (committed) batch.dispatch();
                else if (!subscription_.active()) settle(Outcome::Fault);
            }
        } catch (...) { settle(Outcome::Fault); }
        running_ = false;
        retire();
        if (claim) claim->complete();
        return true;
    }
};
} // namespace oreslang::runtime
