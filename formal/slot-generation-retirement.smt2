; Abstract one-slot refinement of the mutex-serialized native ledger.
; Peer charges are fixed during this atomic step. Limit represents UINT64_MAX.
(set-logic QF_LIA)
(declare-const limit Int)
(declare-const g Int)
(declare-const active Bool)
(declare-const a Int)
(declare-const b Int)
(declare-const pa Int)
(declare-const pb Int)
(declare-const ca Int)
(declare-const cb Int)
(declare-const ra Int)
(declare-const rb Int)
(declare-const rg Int)
(declare-const same-owner Bool)
(declare-const selected Bool)
(declare-const op Int)
(define-fun inv ((gen Int) (live Bool) (x Int) (y Int)) Bool
  (and (<= 1 gen limit) (=> live (< gen limit))
       (<= 0 x) (<= 0 y) (=> (not live) (and (= x 0) (= y 0)))
       (<= (+ pa x) ca) (<= (+ pb y) cb)))
(assert (and (> limit 1) (<= 0 pa ca) (<= 0 pb cb) (>= ra 0) (>= rb 0) (inv g active a b)))
(define-fun reserve () Bool (and (= op 1) selected (not active) (< g limit) (<= (+ pa ra) ca) (<= (+ pb rb) cb)))
(define-fun refund () Bool (and (= op 2) same-owner active (= rg g)))
(define-fun ng () Int (ite refund (+ g 1) g))
(define-fun nl () Bool (ite reserve true (ite refund false active)))
(define-fun na () Int (ite reserve ra (ite refund 0 a)))
(define-fun nb () Int (ite reserve rb (ite refund 0 b)))
; 1: full inductive invariant.
(push)(assert (not (inv ng nl na nb)))(check-sat)(pop)
; 2: retirement denies admission.
(push)(assert (and (= g limit) reserve))(check-sat)(pop)
; 3: retired state is absorbing.
(push)(assert (and (= g limit) (or (not (= ng g)) nl (not (= na 0)) (not (= nb 0)))))(check-sat)(pop)
; 4: stale or foreign receipt cannot refund.
(push)(assert (and refund (or (not same-owner) (not (= rg g)))))(check-sat)(pop)
; 5: valid live cleanup always enabled, even at last usable generation.
(push)(assert (and (= op 2) same-owner active (= rg g) (not refund)))(check-sat)(pop)
; 6: refund advances exactly one, clears all charges and active flag.
(push)(assert (and refund (or (not (= ng (+ g 1))) nl (not (= na 0)) (not (= nb 0)))))(check-sat)(pop)
; 7: rejection stutters.
(push)(assert (and (not reserve) (not refund) (or (not (= ng g)) (not (= nl active)) (not (= na a)) (not (= nb b)))))(check-sat)(pop)
; 8: reservation is exact and does not advance generation.
(push)(assert (and reserve (or (not (= ng g)) (not nl) (not (= na ra)) (not (= nb rb)))))(check-sat)(pop)
; Witnesses: last admission, final refund to retirement, denied stale and foreign receipts.
(push)(assert (and reserve (= g (- limit 1))))(check-sat)(pop)
(push)(assert (and refund (= g (- limit 1)) (= ng limit)))(check-sat)(pop)
(push)(assert (and (= op 2) same-owner active (< rg g) (not refund)))(check-sat)(pop)
(push)(assert (and (= op 2) (not same-owner) active (= rg g) (not refund)))(check-sat)(pop)
