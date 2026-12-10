; Java global token issuer, serialized successful CAS transitions.
; Zero is terminal exhaustion; token bit patterns are unsigned.
(set-logic QF_BV)
(declare-const n (_ BitVec 64))
(declare-const old (_ BitVec 64))
(declare-const eligible Bool)
(declare-const eligible2 Bool)
(define-fun z () (_ BitVec 64) (_ bv0 64))
(define-fun one () (_ BitVec 64) (_ bv1 64))
(define-fun max () (_ BitVec 64) #xffffffffffffffff)
(define-fun before ((t (_ BitVec 64)) (next (_ BitVec 64))) Bool
  (or (= t z) (= next z) (bvult t next)))
(assert (before old n))
(define-fun mint ((next (_ BitVec 64)) (ok Bool)) (_ BitVec 64)
  (ite (and ok (distinct next z)) next z))
(define-fun advance ((next (_ BitVec 64)) (token (_ BitVec 64))) (_ BitVec 64)
  (ite (distinct token z) (bvadd next one) next))
(define-fun t1 () (_ BitVec 64) (mint n eligible))
(define-fun n1 () (_ BitVec 64) (advance n t1))
(define-fun t2 () (_ BitVec 64) (mint n1 eligible2))
(define-fun n2 () (_ BitVec 64) (advance n1 t2))
; 1. Prior issued token remains strictly before next or exhausted.
(push)(assert (not (before old n1)))(check-sat)(pop)
; 2. New token is strictly before next or exhausted.
(push)(assert (not (before t1 n1)))(check-sat)(pop)
; 3. No nonzero prior token reissued.
(push)(assert (and (distinct t1 z) (= t1 old)))(check-sat)(pop)
; 4. Two successive successful mints cannot alias.
(push)(assert (and (distinct t1 z) (= t1 t2)))(check-sat)(pop)
; 5. Exhaustion is absorbing.
(push)(assert (and (= n z) (or (distinct n1 z) (distinct n2 z) (distinct t1 z) (distinct t2 z))))(check-sat)(pop)
; 6. Denial does not consume a token.
(push)(assert (and (not eligible) (or (distinct t1 z) (distinct n1 n))))(check-sat)(pop)
; 7. Last token is valid, then terminal exhaustion.
(push)(assert (and (= n max) eligible (or (distinct t1 max) (distinct n1 z) (distinct t2 z))))(check-sat)(pop)
; Witnesses: signed boundary, last mint, denial with remaining headroom.
(push)(assert (and (= n #x7fffffffffffffff) eligible (= n1 #x8000000000000000)))(check-sat)(pop)
(push)(assert (and (= n max) eligible (= t1 max) (= n1 z)))(check-sat)(pop)
(push)(assert (and (= n one) (not eligible) (= n1 one) (= t1 z)))(check-sat)(pop)
