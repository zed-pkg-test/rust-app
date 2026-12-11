; Per-pool projection of an atomic ledger with arbitrary finite peer count.
; peer is the sum of all other owners' charges, held fixed in this step.
; Assumes consistent initial accounting, authentic receipts and trusted callbacks.
; Mathematical sum is represented at 65 bits to expose uint64 wraparound.
(set-logic QF_BV)
(declare-const cap (_ BitVec 64))
(declare-const peer (_ BitVec 64))
(declare-const used (_ BitVec 64))
(declare-const charge (_ BitVec 64))
(declare-const live (_ BitVec 64))
(declare-const peer-live (_ BitVec 64))
(declare-const req (_ BitVec 64))
(declare-const active Bool)
(declare-const eligible Bool)
(declare-const authentic Bool)
(declare-const op (_ BitVec 3))
(define-fun zero () (_ BitVec 64) (_ bv0 64))
(define-fun wide ((x (_ BitVec 64))) (_ BitVec 65) ((_ zero_extend 1) x))
(define-fun sum ((a (_ BitVec 64)) (b (_ BitVec 64))) (_ BitVec 65) (bvadd (wide a) (wide b)))
(define-fun inv ((u (_ BitVec 64)) (c (_ BitVec 64)) (l (_ BitVec 64)) (a Bool)) Bool
  (and (= (wide u) (sum peer c)) (bvule u cap) (bvule l c)
       (bvule peer-live peer) (=> (not a) (= c zero))))
(assert (inv used charge live active))
; eligible abstracts global request presence, other pools' capacity and slot eligibility.
(define-fun admit () Bool (and (= op #b001) (not active) eligible (bvule req (bvsub cap used))))
(define-fun allocate () Bool (and (= op #b010) active (= live zero)))
(define-fun release () Bool (and (= op #b011) active))
(define-fun refund () Bool (and (= op #b100) active authentic (= live zero)))
(define-fun nu () (_ BitVec 64) (ite admit (bvadd used req) (ite refund (bvsub used charge) used)))
(define-fun nc () (_ BitVec 64) (ite admit req (ite refund zero charge)))
(define-fun nl () (_ BitVec 64) (ite allocate charge (ite release zero live)))
(define-fun na () Bool (ite admit true (ite refund false active)))
; 1. Exact accounting, capacity and backing invariants inductive.
(push)(assert (not (inv nu nc nl na)))(check-sat)(pop)
; 2. Admission never wraps uint64 and never exceeds cap.
(push)(assert (and admit (or (distinct (wide nu) (sum used req)) (bvugt nu cap))))(check-sat)(pop)
; 3. Refund never underflows and exactly preserves peer charge.
(push)(assert (and refund (or (bvult used charge) (distinct nu peer))))(check-sat)(pop)
; 4. Physical backing over all owners never exceeds charged bytes.
(push)(assert (bvugt (sum peer-live nl) (wide nu)))(check-sat)(pop)
; 5. Refund requires actual drain and authentic receipt.
(push)(assert (and refund (or (not authentic) (distinct live zero))))(check-sat)(pop)
; 6. No accounting mutation during callbacks.
(push)(assert (and (or (= op #b010) (= op #b011)) (or (distinct nu used) (distinct nc charge) (distinct na active))))(check-sat)(pop)
; 7. Rejected operations stutter.
(push)(assert (and (not admit) (not allocate) (not release) (not refund) (or (distinct nu used) (distinct nc charge) (distinct nl live) (distinct na active))))(check-sat)(pop)
; 8. Successful admission records exact request.
(push)(assert (and admit (or (distinct nc req) (not na))))(check-sat)(pop)
; Reachability: maximum capacity admission, final refund with peer charge,
; live release, denied over-capacity request.
(push)(assert (and admit (= cap #xffffffffffffffff) (= nu cap) (distinct req zero)))(check-sat)(pop)
(push)(assert (and refund (distinct peer zero) (distinct charge zero)))(check-sat)(pop)
(push)(assert (and release (distinct live zero) (= nl zero)))(check-sat)(pop)
(push)(assert (and (= op #b001) eligible (not active) (bvugt req (bvsub cap used)) (not admit)))(check-sat)(pop)
