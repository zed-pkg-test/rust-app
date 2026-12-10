; Abstract version headroom: every outstanding cleanup reserves one version.
; Admission consumes one version now and reserves one for its terminal cleanup.
; Assumes atomic operations, exactly one cleanup per live reservation, positive fixed limit.
(set-logic QF_LIA)
(declare-const limit Int)
(declare-const v Int)
(declare-const debt Int)
(declare-const op Int)
(declare-const fresh Bool)
(define-fun admit () Bool (and (= op 1) fresh (<= (+ v debt 2) limit)))
(define-fun cleanup () Bool (and (= op 2) (> debt 0) (< v limit)))
(define-fun qv () Int (ite (or admit cleanup) (+ v 1) v))
(define-fun qd () Int (+ debt (ite admit 1 0) (ite cleanup (- 1) 0)))
(assert (and (> limit 0) (<= 0 v) (<= 0 debt) (<= (+ v debt) limit) (<= 0 op 2)))
; Safety and conditional progress.
(push) (assert (not (<= (+ qv qd) limit))) (check-sat) (pop)
(push) (assert (not (<= 0 qd))) (check-sat) (pop)
(push) (assert (and (> debt 0) (= op 2) (not cleanup))) (check-sat) (pop)
(push) (assert (and (= v limit) (or admit cleanup))) (check-sat) (pop)
(push) (assert (and (= op 1) (not fresh) admit)) (check-sat) (pop)
(push) (assert (and (not admit) (not cleanup) (or (not (= qv v)) (not (= qd debt))))) (check-sat) (pop)
(push) (assert (and cleanup (not (= (+ qv qd) (+ v debt))))) (check-sat) (pop)
; Reachability: last admissible reservation, final cleanup, and rejection with only cleanup headroom.
(push) (assert (and admit (= (+ qv qd) limit))) (check-sat) (pop)
(push) (assert (and cleanup (= qv limit) (= qd 0))) (check-sat) (pop)
(push) (assert (and (= op 1) fresh (> debt 0) (= (+ v debt) limit) (not admit))) (check-sat) (pop)
