"""Bounded two-owner, two-pool synchronous callback transition model."""
from itertools import product
from collections import deque

# (phase, charged, live mask): allocation and release callbacks split into
# begin/end steps; backing remains live until release end.
initial=((0,False,0),(0,False,0))
def explore(cap, req, mutant=''):
    def used(s):
        return tuple(sum(req[i][p] for i in range(2) if s[i][1]) for p in range(2))
    def invariant(s):
        u=used(s)
        return all(u[p]<=cap[p] for p in range(2)) and all(not mask or charged for _,charged,mask in s)
    def nexts(s,i):
        phase,charged,mask=s[i]; u=used(s)
        if phase==0:
            if all(u[p]+req[i][p]<=cap[p] for p in range(2) if mutant!='omit-second-capacity' or p==0):
                yield (1,True,0)
        elif phase==1: # first allocation success or failure
            yield (2,charged,1); yield (9,charged,0)
        elif phase==2: # second allocation success or failure
            yield (3,charged,3); yield (4,charged,1)
        elif phase==3: yield (5,False if mutant=='early-refund' else charged,mask)
        elif phase==4: yield (8,False if mutant=='early-refund' else charged,mask)
        elif phase==5: yield (6,charged,2)
        elif phase==6: yield (9,charged,mask) if mutant=='skip-second-release' else (7,charged,mask)
        elif phase in (7,8): yield (9,charged,0)
        elif phase==9: yield (10,False,mask)
    seen={initial}; todo=deque([initial]); transitions=0
    while todo:
        s=todo.popleft()
        for i in range(2):
            for n in nexts(s,i):
                q=list(s); q[i]=n; q=tuple(q); transitions+=1
                if not invariant(q): return False,len(seen),transitions
                if q not in seen: seen.add(q); todo.append(q)
    return True,len(seen),transitions

def main():
    states=transitions=configs=0
    for ca,cb,a,b,c,d in product(range(1,5),range(1,5),range(1,3),range(1,3),range(1,3),range(1,3)):
        ok,s,t=explore((ca,cb),((a,b),(c,d)))
        assert ok; configs+=1; states+=s; transitions+=t
    for mutant in ('early-refund','skip-second-release','omit-second-capacity'):
        assert not explore((2,2),((1,2),(1,2)),mutant)[0],mutant
        print('MODEL_MUTANT_DETECTED',mutant)
    print(f'RECLAIM_MODEL_PASS configs={configs} states={states} transitions={transitions} mutants=3')
if __name__=='__main__': main()
