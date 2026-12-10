; Abstract two-pool serialized admission after optimistic preparation.
; All values are mathematical integers; no concrete lock or CAS refinement.
(set-logic QF_LIA)
(declare-const ca Int)
(declare-const cb Int)
(declare-const pa Int)
(declare-const pb Int)
(declare-const a Int)
(declare-const b Int)
(declare-const x Int)
(declare-const y Int)
(assert (and (<= 0 pa ca) (<= 0 pb cb) (> a 0) (> b 0) (> x 0) (> y 0)))
(define-fun fits ((u Int) (v Int) (r Int) (s Int)) Bool
 (and (<= r (- ca u)) (<= s (- cb v))))
(define-fun first () Bool (fits pa pb a b))
(define-fun u () Int (+ pa (ite first a 0)))
(define-fun v () Int (+ pb (ite first b 0)))
(define-fun second () Bool (fits u v x y))
(define-fun final-a () Int (+ u (ite second x 0)))
(define-fun final-b () Int (+ v (ite second y 0)))
; Safety: after both admission attempts neither capacity is exceeded.
(push)(assert (or (> final-a ca) (> final-b cb)))(check-sat)(pop)
; Failed second commit preserves both pools.
(push)(assert (not second))(assert (or (distinct final-a u) (distinct final-b v)))(check-sat)(pop)
; Successful second commit charges exactly the request.
(push)(assert second)(assert (or (distinct final-a (+ u x)) (distinct final-b (+ v y))))(check-sat)(pop)
; Neither claim can erase pre-existing charge.
(push)(assert (or (< final-a pa) (< final-b pb)))(check-sat)(pop)
; Both fit initially but cannot both commit if their sum exceeds capacity.
(push)(assert first)(assert (fits pa pb x y))(assert (or (> (+ pa a x) ca) (> (+ pb b y) cb)))(assert second)(check-sat)(pop)
; Witness: both commit at exact capacity.
(push)(assert first)(assert second)(assert (= final-a ca))(assert (= final-b cb))(check-sat)(pop)
; Witness: preparation succeeded but commit must deny after first admission.
(push)(assert first)(assert (fits pa pb x y))(assert (not second))(check-sat)(pop)
