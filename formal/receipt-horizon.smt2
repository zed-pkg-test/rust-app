; Abstract comparison: one global monotone issuer vs per-slot generations.
; Mathematical counters represent non-wrapping unsigned values. Two representative
; slots; issued counts all successful reservations in the global namespace.
; This proves conditional admission-horizon equivalence, not native refinement.
(set-logic QF_LIA)
(declare-const limit Int)
(declare-const issued Int)
(declare-const r0 Int)
(declare-const r1 Int)
(declare-const a0 Bool)
(declare-const a1 Bool)
(declare-const fit Bool)
(declare-const selected Bool)
(assert (and (> limit 1) (<= 0 issued) (<= issued limit)
 (<= 0 r0) (<= 0 r1) (< r0 limit) (< r1 limit)
 (<= (+ r0 r1 (ite a0 1 0) (ite a1 1 0)) issued)
 (=> a0 (< (+ r0 1) limit)) (=> a1 (< (+ r1 1) limit))))
(define-fun global () Bool (and fit selected (< issued limit) (or (not a0) (not a1))))
(define-fun local () Bool (and fit selected (or (and (not a0) (< (+ r0 1) limit)) (and (not a1) (< (+ r1 1) limit)))))
; 1. With global headroom, both admission predicates are equal.
(push)(assert (< issued limit))(assert (distinct global local))(check-sat)(pop)
; 2. A slot cannot exhaust before the aggregate issuer while it is the only free slot.
(push)(assert (< issued (- limit 1)))(assert (>= (+ r0 1) limit))(check-sat)(pop)
; 3. Symmetric slot bound.
(push)(assert (< issued (- limit 1)))(assert (>= (+ r1 1) limit))(check-sat)(pop)
; 4. No admission when selection/capacity/slot conditions reject both schemes.
(push)(assert (or (not fit) (not selected) (and a0 a1)))(assert (or global local))(check-sat)(pop)
; 5. Global issuer cannot admit after terminal exhaustion.
(push)(assert (= issued limit))(assert global)(check-sat)(pop)
; 6. A local ledger cannot admit if both free slots have retired.
(push)(assert (and (= (+ r0 1) limit) (= (+ r1 1) limit)))(assert local)(check-sat)(pop)
; 7. Strengthened check: before global exhaustion, an eligible request and a free
; slot cannot be denied by both per-slot generation ceilings.
(push)(assert (< issued limit))(assert fit)(assert selected)
      (assert (or (not a0) (not a1)))(assert (not local))(check-sat)(pop)
; 8. Nonvacuity: both schemes admit a fresh reservation.
(push)(assert (= issued 0))(assert global)(assert local)(check-sat)(pop)
; 9. Global exhaustion may precede local exhaustion when both slots are free.
(push)(assert (= limit 4))(assert (= issued limit))(assert (= r0 3))(assert (= r1 1))
      (assert (not a0))(assert (not a1))(assert local)(assert (not global))(check-sat)(pop)
; 10. Same divergence with one slot active and the other still locally eligible.
(push)(assert (= limit 4))(assert (= issued limit))(assert (= r0 2))(assert (= r1 1))
      (assert (not a0))(assert a1)(assert local)(assert (not global))(check-sat)(pop)
; 11. A slot may be retired while its peer still admits before global exhaustion.
(push)(assert (= limit 4))(assert (= issued 3))(assert (= r0 3))(assert (= r1 0))
      (assert (not a0))(assert (not a1))(assert global)(assert local)(check-sat)(pop)
