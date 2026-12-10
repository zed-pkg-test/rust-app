(set-logic ALL)
(set-option :timeout 5000)
; One step of a 64-bit unsigned magnitude remainder, m <= 2^63.
(declare-const m (_ BitVec 64))
(declare-const r (_ BitVec 64))
(declare-const b (_ BitVec 64))
(define-fun valid () Bool (and (distinct m #x0000000000000000) (bvule m #x8000000000000000) (bvult r m) (bvule b #x0000000000000001)))
(define-fun t () (_ BitVec 64) (bvadd (bvshl r #x0000000000000001) b))
(define-fun take () Bool (bvuge t m))
(define-fun next () (_ BitVec 64) (ite take (bvsub t m) t))
(define-fun wide () (_ BitVec 65) (bvadd (bvshl ((_ zero_extend 1) r) (_ bv1 65)) ((_ zero_extend 1) b)))
; No overflow in doubling a valid partial remainder and appending a bit.
(push) (assert (and valid (distinct ((_ zero_extend 1) t) wide))) (check-sat) (pop)
; One subtraction suffices, even for magnitude 2^63.
(push) (assert (and valid (not (bvult wide (bvshl ((_ zero_extend 1) m) (_ bv1 65)))))) (check-sat) (pop)
(push) (assert (and valid (not (bvult next m)))) (check-sat) (pop)
; The quotient bit and remainder exactly reconstruct the widened step.
(push) (assert (and valid (distinct wide (bvadd ((_ zero_extend 1) next) (ite take ((_ zero_extend 1) m) (_ bv0 65)))))) (check-sat) (pop)
; Base state and positive control.
(push) (assert (and valid (= r #x0000000000000000) (= b #x0000000000000000) (distinct next #x0000000000000000))) (check-sat) (pop)
(push) (assert (and valid (= m #x8000000000000000) (= r #x7fffffffffffffff) (= b #x0000000000000001) take)) (check-sat) (pop)
; Negative controls: strict compare, unconditional subtraction, dropped bit.
(push) (assert (and valid (distinct next (ite (bvugt t m) (bvsub t m) t)))) (check-sat) (pop)
(push) (assert (and valid (distinct next (bvsub t m)))) (check-sat) (pop)
(push) (assert (and valid (distinct next (ite (bvuge (bvshl r #x0000000000000001) m) (bvsub (bvshl r #x0000000000000001) m) (bvshl r #x0000000000000001))))) (check-sat) (pop)
; Integer induction: prefix p = q*d + s, append bit c and quotient bit k.
(declare-const p Int)
(declare-const q Int)
(declare-const d Int)
(declare-const s Int)
(declare-const c Int)
(define-fun v () Bool (and (> d 0) (>= q 0) (>= s 0) (< s d) (= p (+ (* q d) s)) (or (= c 0) (= c 1))))
(define-fun z () Int (+ (* 2 s) c))
(define-fun k () Int (ite (>= z d) 1 0))
(define-fun sn () Int (- z (* k d)))
(define-fun qn () Int (+ (* 2 q) k))
(push) (assert (and v (distinct (+ (* 2 p) c) (+ (* qn d) sn)))) (check-sat) (pop)
(push) (assert (and v (or (< sn 0) (>= sn d) (< qn 0)))) (check-sat) (pop)
; Uniqueness: two exact decompositions with canonical nonnegative remainders.
(declare-const q2 Int)
(declare-const s2 Int)
(push) (assert (and v (>= q2 0) (>= s2 0) (< s2 d) (= p (+ (* q2 d) s2)) (or (distinct q q2) (distinct s s2)))) (check-sat) (pop)
