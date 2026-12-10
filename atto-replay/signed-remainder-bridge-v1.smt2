(set-logic QF_BV)
(set-option :timeout 4000)
(declare-const a (_ BitVec 64))
(declare-const d (_ BitVec 64))
(declare-const u (_ BitVec 64))
(define-fun zero () (_ BitVec 64) #x0000000000000000)
(define-fun min64 () (_ BitVec 64) #x8000000000000000)
(define-fun max64 () (_ BitVec 64) #x7fffffffffffffff)
(define-fun mag ((x (_ BitVec 64))) (_ BitVec 64) (ite (bvslt x zero) (bvneg x) x))
(define-fun m () (_ BitVec 64) (mag d))
; u abstracts the unsigned remainder. Only its magnitude bound is assumed.
(define-fun valid () Bool (and (distinct d zero) (bvult u m)))
(define-fun r () (_ BitVec 64) (ite (bvslt a zero) (bvneg u) u))
(define-fun n () (_ BitVec 64) (ite (bvslt r zero) (ite (bvslt d zero) (bvsub r d) (bvadd r d)) r))
(define-fun expected () (_ BitVec 64) (ite (and (bvslt a zero) (distinct u zero)) (bvsub m u) u))
; Unsigned magnitude including MIN is represented without signed abs overflow.
(push) (assert (and (distinct d zero) (or (= m zero) (bvugt m min64)))) (check-sat) (pop)
; Valid unsigned remainder fits signed positive range.
(push) (assert (and valid (bvugt u max64))) (check-sat) (pop)
; Sign and absolute magnitude of reconstructed truncating remainder.
(push) (assert (and valid (or (distinct (mag r) u) (and (distinct r zero) (distinct (bvslt r zero) (bvslt a zero)))))) (check-sat) (pop)
; Normalized value has the independent unsigned-magnitude expression.
(push) (assert (and valid (distinct n expected))) (check-sat) (pop)
; Result is nonnegative and less than divisor magnitude, including MIN.
(push) (assert (and valid (or (bvslt n zero) (not (bvult n m))))) (check-sat) (pop)
; Sign-extended correction agrees with widened mathematical addition.
(push) (assert (and valid (bvslt r zero) (distinct ((_ sign_extend 1) n) (bvadd ((_ sign_extend 1) r) ((_ zero_extend 1) m))))) (check-sat) (pop)
; Actual signed-remainder endpoint identities; these use bvsrem directly.
(push) (assert (distinct (bvsrem a #xffffffffffffffff) zero)) (check-sat) (pop)
(push) (assert (distinct (bvsrem a min64) (ite (= a min64) zero a))) (check-sat) (pop)
(push) (assert (distinct (bvsrem a #x0000000000000002) (ite (bvslt a zero) (bvneg (bvand a #x0000000000000001)) (bvand a #x0000000000000001)))) (check-sat) (pop)
; Nonvacuity and negative controls.
(push) (assert (and valid (= d min64) (= a #xffffffffffffffff) (= u #x0000000000000001))) (check-sat) (pop)
(push) (assert (and valid (distinct r expected))) (check-sat) (pop)
(push) (assert (and valid (bvslt r zero) (distinct (bvadd r d) expected))) (check-sat) (pop)
