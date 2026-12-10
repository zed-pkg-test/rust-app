; Pointwise inductive receipt-ledger properties for arbitrary positive capacity
; and issuer bound. Model serialized trusted host calls. A map entry of zero
; means absent. Cardinality is abstracted by count; this is not a proof that
; the Rust HashMap implements that abstraction, or that I/O has terminated.
(set-logic QF_AUFLIA)
(declare-const C Int)
(declare-const M Int)
(declare-const n Int)
(declare-const count Int)
(declare-const phase Int) ; 0 running, 1 quiescing, 2 destroyed
(declare-const L (Array Int Int))
(declare-const op Int)
(declare-const q Int)
(declare-const old Int)
(declare-const ledger Int)
(declare-const generation Int)
(declare-const receipt-ledger Int)
(declare-const receipt-generation Int)
(declare-const receipt-serial Int)
(define-fun inv ((N Int)(K Int)(P Int)) Bool
 (and (<= 1 N) (<= N M) (<= 0 K) (<= K C)
      (<= 0 P) (<= P 2) (=> (= P 2) (= K 0))))
(define-fun register-ok () Bool
 (and (= phase 0) (> op 0) (= (select L op) 0) (< count C) (< n M)))
(define-fun complete-ok () Bool
 (and (not (= phase 2)) (> op 0) (> receipt-serial 0)
      (= ledger receipt-ledger) (= generation receipt-generation)
      (= (select L op) receipt-serial)))
(assert (> C 0))
(assert (> M 1))
; 1: initial bounds.
(push)(assert (not (inv 1 0 0)))(check-sat)(pop)
(assert (inv n count phase))
; 2: registration preserves arithmetic invariants.
(push)(assert register-ok)(assert (not (inv (+ n 1) (+ count 1) phase)))(check-sat)(pop)
; 3: pointwise historical serial bound preserved by registration.
(push)(assert register-ok)(assert (<= 0 (select L q)))(assert (< (select L q) n))
(assert (not (and (<= 0 (select (store L op n) q)) (< (select (store L op n) q) (+ n 1)))))(check-sat)(pop)
; 4: registration cannot reuse a historical serial.
(push)(assert register-ok)(assert (> old 0))(assert (< old n))(assert (= old n))(check-sat)(pop)
; 5: unrelated map entries unchanged on registration.
(push)(assert register-ok)(assert (not (= q op)))(assert (not (= (select (store L op n) q) (select L q))))(check-sat)(pop)
; 6: exact valid completion decreases credit, assuming positive live count.
(push)(assert complete-ok)(assert (> count 0))(assert (not (inv n (- count 1) phase)))(check-sat)(pop)
; 7: completion clears only the selected entry.
(push)(assert complete-ok)(assert (not (and (= (select (store L op 0) op) 0)
 (=> (not (= q op)) (= (select (store L op 0) q) (select L q))))))(check-sat)(pop)
; 8-10: stale serial, foreign ledger, wrong generation cannot acknowledge.
(push)(assert complete-ok)(assert (not (= receipt-serial (select L op))))(check-sat)(pop)
(push)(assert complete-ok)(assert (not (= ledger receipt-ledger)))(check-sat)(pop)
(push)(assert complete-ok)(assert (not (= generation receipt-generation)))(check-sat)(pop)
; 11: exhausted issuer denies registration even when capacity is free.
(push)(assert (= n M))(assert register-ok)(check-sat)(pop)
; 12: quiescing cannot admit.
(push)(assert (= phase 1))(assert register-ok)(check-sat)(pop)
; 13: failure preserves live ownership and transitions to destroyed only if empty.
(push)(assert (= phase 0))(assert (not (inv n count (ite (= count 0) 2 1))))(check-sat)(pop)
; 14: explicit drained destruction preserves the invariant.
(push)(assert (= phase 1))(assert (= count 0))(assert (not (inv n count 2)))(check-sat)(pop)
; Negative controls (SAT): weakened receipt guards / admission / retirement.
; 15: stale serial accepted if serial comparison omitted.
(push)(assert (= phase 0))(assert (> op 0))(assert (> receipt-serial 0))(assert (> (select L op) 0))
(assert (not (= receipt-serial (select L op))))(assert (= ledger receipt-ledger))(assert (= generation receipt-generation))(check-sat)(pop)
; 16: foreign ledger admitted if ledger guard omitted.
(push)(assert (= phase 0))(assert (> op 0))(assert (> receipt-serial 0))(assert (= (select L op) receipt-serial))
(assert (not (= ledger receipt-ledger)))(assert (= generation receipt-generation))(check-sat)(pop)
; 17: ignoring generation admits a receipt from another incarnation.
(push)(assert (= phase 0))(assert (> op 0))(assert (> receipt-serial 0))(assert (= (select L op) receipt-serial))
(assert (= ledger receipt-ledger))(assert (not (= generation receipt-generation)))(check-sat)(pop)
; 18: incrementing a saturated issuer violates its bound.
(push)(assert (= n M))(assert (not (inv (+ n 1) count phase)))(check-sat)(pop)
; 19: premature destruction with live ownership violates the invariant.
(push)(assert (= phase 1))(assert (> count 0))(assert (not (inv n count 2)))(check-sat)(pop)
