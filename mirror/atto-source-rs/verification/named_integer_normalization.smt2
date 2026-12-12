; Abstract signed remainder normalization, shared across compiler backends.
; Assumes a valid truncating remainder. Does not prove division or lowering.
(set-logic QF_LIA)
(declare-const d Int)
(declare-const r Int)
(define-fun lo () Int (- 9223372036854775808))
(define-fun hi () Int 9223372036854775807)
(define-fun mag () Int (ite (< d 0) (- d) d))
(define-fun valid () Bool (and (<= lo d) (<= d hi) (distinct d 0) (< (- mag) r) (< r mag)))
(define-fun normalized () Int (ite (< r 0) (ite (> d 0) (+ r d) (- r d)) r))
; Nonnegative and strictly below mathematical divisor magnitude.
(push) (assert (and valid (or (< normalized 0) (>= normalized mag)))) (check-sat) (pop)
; Selected adjustment is representable even at d = MIN.
(push) (assert (and valid (or (< normalized lo) (> normalized hi)))) (check-sat) (pop)
; Congruence: normalization changes the remainder by zero or one divisor.
(push) (assert (and valid (distinct normalized r) (distinct normalized (+ r d)) (distinct normalized (- r d)))) (check-sat) (pop)
; Nonnegative remainder must be unchanged.
(push) (assert (and valid (>= r 0) (distinct normalized r))) (check-sat) (pop)
; Negative remainder must be adjusted, including a negative divisor.
(push) (assert (and valid (< r 0) (distinct normalized (+ r mag)))) (check-sat) (pop)
; Mutation controls: no normalization; always add signed divisor.
(push) (assert (and valid (< r 0))) (check-sat) (pop)
(push) (assert (and valid (< r 0) (< d 0) (< (+ r d) 0))) (check-sat) (pop)
; Endpoint witness: d = MIN, r = -1, normalized = MAX.
(push) (assert (and valid (= d lo) (= r (- 1)) (= normalized hi))) (check-sat) (pop)
