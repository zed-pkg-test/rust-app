; Machine-width refinement of abstract signed remainder normalization.
; r is assumed a valid truncating remainder; division itself is not modeled.
(set-logic QF_BV)
(declare-const d (_ BitVec 64))
(declare-const r (_ BitVec 64))
(define-fun zero () (_ BitVec 64) (_ bv0 64))
(define-fun dz () (_ BitVec 65) ((_ sign_extend 1) d))
(define-fun rz () (_ BitVec 65) ((_ sign_extend 1) r))
(define-fun mag () (_ BitVec 65) (ite (bvslt d zero) (bvneg dz) dz))
(define-fun valid () Bool (and (distinct d zero) (bvslt (bvneg mag) rz) (bvslt rz mag)))
(define-fun wide () (_ BitVec 65) (ite (bvslt r zero) (bvadd rz mag) rz))
(define-fun native () (_ BitVec 64) (ite (bvslt r zero) (ite (bvsgt d zero) (bvadd r d) (bvsub r d)) r))
; Exact refinement of selected machine-width result to widened arithmetic.
(push) (assert (and valid (distinct ((_ sign_extend 1) native) wide))) (check-sat) (pop)
; Signed output nonnegative, mathematical unsigned magnitude bound.
(push) (assert (and valid (or (bvslt native zero) (not (bvslt ((_ sign_extend 1) native) mag))))) (check-sat) (pop)
; Positive remainder is unchanged.
(push) (assert (and valid (bvsge r zero) (distinct native r))) (check-sat) (pop)
; Negative remainder is changed by exactly one mathematical magnitude.
(push) (assert (and valid (bvslt r zero) (distinct ((_ sign_extend 1) native) (bvadd rz mag)))) (check-sat) (pop)
; Mutation: no adjustment.
(push) (assert (and valid (distinct r native))) (check-sat) (pop)
; Mutation: always add signed divisor when remainder is negative.
(push) (assert (and valid (bvslt r zero) (bvslt d zero) (distinct (bvadd r d) native))) (check-sat) (pop)
; Boundary witness: MIN divisor and -1 remainder yield MAX.
(push) (assert (and valid (= d #x8000000000000000) (= r #xffffffffffffffff) (= native #x7fffffffffffffff))) (check-sat) (pop)
