; MODEL_ONLY: serialized composition of a mutable loan and one request debt.
; This abstracts protocol payload/labels, physical callback execution and transport authentication.
; phase: 0 ready, 1 admitted, 2 committed, 3 cancellation drain, 4 aborted, 5 closed.
; op: 0 acquire loan, 1 release loan, 2 admit, 3 commit, 4 reply/retire,
; 5 cancel, 6 acknowledge drain, 7 normal close, 8 restart, 9 abort ready.
(set-logic ALL)
(declare-const p Int)
(declare-const loan Bool)
(declare-const debt Bool)
(declare-const epoch (_ BitVec 64))
(declare-const lseq (_ BitVec 64))
(declare-const rseq (_ BitVec 64))
(declare-const op Int)
; The two capability domains are deliberately disjoint even if counters collide.
(declare-const kind Int)
(declare-const e (_ BitVec 64))
(declare-const q (_ BitVec 64))
(define-fun zero () (_ BitVec 64) #x0000000000000000)
(define-fun one () (_ BitVec 64) #x0000000000000001)
(define-fun max64 () (_ BitVec 64) #xffffffffffffffff)
(define-fun inv ((s Int) (l Bool) (d Bool) (g (_ BitVec 64)) (ls (_ BitVec 64)) (rs (_ BitVec 64))) Bool
  (and (<= 0 s 5) (distinct g zero)
       (= d (or (= s 1) (= s 2) (= s 3)))
       (=> l (and (= s 0) (distinct ls zero)))
       (=> d (and (not l) (distinct rs zero)))))
(define-fun loan-auth () Bool (and (= kind 0) (= e epoch) (= q lseq)))
(define-fun req-auth () Bool (and (= kind 1) (= e epoch) (= q rseq)))
(define-fun acquire () Bool (and (= op 0) (= p 0) (not loan) (distinct lseq max64)))
(define-fun release () Bool (and (= op 1) loan loan-auth))
(define-fun admit () Bool (and (= op 2) (= p 0) (not loan) (distinct rseq max64)))
(define-fun commit () Bool (and (= op 3) (= p 1) req-auth))
(define-fun reply () Bool (and (= op 4) (= p 2) req-auth))
(define-fun cancel () Bool (and (= op 5) (or (= p 1) (= p 2)) req-auth))
(define-fun ack () Bool (and (= op 6) (= p 3) req-auth))
(define-fun close-ok () Bool (and (= op 7) (= p 0) (not loan)))
(define-fun restart-ok () Bool (and (= op 8) (or (= p 4) (= p 5)) (distinct epoch max64)))
(define-fun abort-ok () Bool (and (= op 9) (= p 0) (not loan)))
(define-fun np () Int (ite admit 1 (ite commit 2 (ite reply 0 (ite cancel 3 (ite (or ack abort-ok) 4 (ite close-ok 5 (ite restart-ok 0 p))))))))
(define-fun nl () Bool (ite acquire true (ite release false loan)))
(define-fun nd () Bool (ite admit true (ite (or reply ack) false debt)))
(define-fun ne () (_ BitVec 64) (ite restart-ok (bvadd epoch one) epoch))
(define-fun nls () (_ BitVec 64) (ite restart-ok zero (ite acquire (bvadd lseq one) lseq)))
(define-fun nrs () (_ BitVec 64) (ite restart-ok zero (ite admit (bvadd rseq one) rseq)))
(define-fun accepted () Bool (or acquire release admit commit reply cancel ack close-ok restart-ok abort-ok))
(define-fun same () Bool (and (= np p) (= nl loan) (= nd debt) (= ne epoch) (= nls lseq) (= nrs rseq)))
; 1. Initial state.
(push) (assert (not (inv 0 false false one zero zero))) (check-sat) (pop)
(assert (inv p loan debt epoch lseq rseq))
; 2. Inductive preservation over full-width counters.
(push) (assert (not (inv np nl nd ne nls nrs))) (check-sat) (pop)
; 3. Stale or wrong-domain release cannot affect any modeled field.
(push) (assert (and (= op 1) (or (distinct kind 0) (distinct e epoch) (distinct q lseq)) (not same))) (check-sat) (pop)
; 4. Stale or wrong-domain request operations cannot affect any field.
(push) (assert (and (or (= op 3) (= op 4) (= op 5) (= op 6)) (or (distinct kind 1) (distinct e epoch) (distinct q rseq)) (not same))) (check-sat) (pop)
; 5. No admission across live loan or outstanding request debt.
(push) (assert (and (= op 2) (or loan debt) (not same))) (check-sat) (pop)
; 6. Cancellation preserves physical debt and cannot close or restart.
(push) (assert (and cancel (or (not nd) (distinct np 3) (distinct ne epoch) (distinct nrs rseq)))) (check-sat) (pop)
; 7. No refund without exact reply or drain acknowledgment.
(push) (assert (and debt (not nd) (not (or (and (= op 4) (= p 2) req-auth) (and (= op 6) (= p 3) req-auth))))) (check-sat) (pop)
; 8. No close, abort or restart with live authority or debt.
(push) (assert (and (or (= op 7) (= op 8) (= op 9)) (or loan debt) (not same))) (check-sat) (pop)
; 9. Each loan issuance strictly increases its counter; within epoch no decrease.
(push) (assert (or (and acquire (not (bvugt nls lseq))) (and (= ne epoch) (bvult nls lseq)))) (check-sat) (pop)
; 10. Each request issuance strictly increases its counter; within epoch no decrease.
(push) (assert (or (and admit (not (bvugt nrs rseq))) (and (= ne epoch) (bvult nrs rseq)))) (check-sat) (pop)
; 11. Restart advances epoch without wrap, and starts with no live debt/loan.
(push) (assert (or (and restart-ok (or (not (bvugt ne epoch)) nl nd (distinct np 0) (distinct nls zero) (distinct nrs zero))) (and (= op 8) (= epoch max64) (not same)))) (check-sat) (pop)
; 12. Rejected actions are failure atomic.
(push) (assert (and (not accepted) (not same))) (check-sat) (pop)
; Non-vacuity witnesses under the inductive invariant (not reachability proof).
(push) (assert acquire) (check-sat) (pop)
(push) (assert release) (check-sat) (pop)
(push) (assert admit) (check-sat) (pop)
(push) (assert commit) (check-sat) (pop)
(push) (assert reply) (check-sat) (pop)
(push) (assert cancel) (check-sat) (pop)
(push) (assert ack) (check-sat) (pop)
(push) (assert restart-ok) (check-sat) (pop)
(push) (assert (and (= op 1) loan (= lseq rseq) (= kind 1) (= q lseq) (= e epoch) same (not accepted))) (check-sat) (pop)
(push) (assert (and (= op 6) (= p 3) (= kind 0) (= q rseq) (= e epoch) same (not accepted))) (check-sat) (pop)
