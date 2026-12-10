; Abstract serialized claim lifecycle; peer charges fixed during one transition.
; Generation is a bounded monotone token, not a proof of a concrete ABI or lock.
(set-logic QF_LIA)
(declare-const g Int)
(declare-const token Int)
(declare-const maxg Int)
(declare-const p Int)
(declare-const op Int)
(declare-const a Int)
(declare-const b Int)
(declare-const pa Int)
(declare-const pb Int)
(declare-const ca Int)
(declare-const cb Int)
(define-fun ua ((s Int)) Int (+ pa (ite (= s 0) 0 a)))
(define-fun ub ((s Int)) Int (+ pb (ite (= s 0) 0 b)))
(define-fun inv ((s Int) (n Int)) Bool
 (and (<= 0 s 2) (<= 0 n maxg) (=> (> s 0) (> n 0))
      (<= 0 (ua s) ca) (<= 0 (ub s) cb)))
(assert (and (> maxg 0) (> a 0) (> b 0) (>= pa 0) (>= pb 0) (inv p g)))
(define-fun reserve () Bool (and (= op 0) (= p 0) (= token g) (< g maxg)
 (<= a (- ca (ua p))) (<= b (- cb (ub p)))))
(define-fun drain () Bool (and (= op 1) (= p 1) (= token g)))
(define-fun refund () Bool (and (= op 2) (= p 2) (= token g)))
(define-fun np () Int (ite reserve 1 (ite drain 2 (ite refund 0 p))))
(define-fun ng () Int (ite reserve (+ g 1) g))
; 1: accounting and generation invariant preserved.
(push)(assert (not (inv np ng)))(check-sat)(pop)
; 2: stale token cannot change phase or generation.
(push)(assert (distinct token g))(assert (or (distinct np p) (distinct ng g)))(check-sat)(pop)
; 3: generation never decreases.
(push)(assert (< ng g))(check-sat)(pop)
; 4: terminal generation cannot admit a new claim.
(push)(assert (= g maxg))(assert reserve)(check-sat)(pop)
; 5: live backing cannot be refunded.
(push)(assert (= p 1))(assert (= np 0))(check-sat)(pop)
; 6: a drain cannot change the charge.
(push)(assert drain)(assert (or (distinct (ua np) (ua p)) (distinct (ub np) (ub p))))(check-sat)(pop)
; 7: refund restores precisely the peer charge.
(push)(assert refund)(assert (or (distinct (ua np) pa) (distinct (ub np) pb)))(check-sat)(pop)
; 8: successful reuse advances generation exactly once.
(push)(assert reserve)(assert (distinct ng (+ g 1)))(check-sat)(pop)
; 9-11: nonvacuity witnesses for reuse, drain and refund at terminal generation.
(push)(assert reserve)(assert (> g 0))(check-sat)(pop)
(push)(assert drain)(check-sat)(pop)
(push)(assert refund)(assert (= g maxg))(check-sat)(pop)
