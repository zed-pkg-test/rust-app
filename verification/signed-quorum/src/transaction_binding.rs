//! Candidate transaction payload for the existing signed-quorum host reference.
//! Not a Raft implementation. The enrolled domain must be uniquely allocated to
//! this decision slot. Prepare receipts must come from trusted durable storage;
//! a matching receipt tuple alone does not authenticate a remote participant.
use super::{AcceptVote, Certificate, Id, Reject, Roster, Value};
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct Participant {
    pub id: Id,
    pub epoch: u64,
    pub intent: Value,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Prepared {
    pub plan_digest: Value,
    pub participant: Participant,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Decision {
    Commit,
    Abort,
}

#[derive(Debug, Eq, PartialEq)]
pub enum BindingError {
    InvalidPlan,
    WrongDomain,
    IncompletePrepare,
    Quorum(Reject),
}

pub struct Plan {
    domain: Id,
    digest: Value,
    participants: Vec<Participant>,
}

impl Plan {
    pub fn new(
        domain: Id,
        tenant: Id,
        transaction: Id,
        mut participants: Vec<Participant>,
    ) -> Result<Self, BindingError> {
        if [domain, tenant, transaction].contains(&[0; 16])
            || !(1..=32).contains(&participants.len())
        {
            return Err(BindingError::InvalidPlan);
        }
        participants.sort_by_key(|p| p.id);
        if participants.iter().any(|p| p.id == [0; 16] || p.epoch == 0)
            || participants.windows(2).any(|w| w[0].id == w[1].id)
        {
            return Err(BindingError::InvalidPlan);
        }
        let mut h = Sha256::new();
        h.update(b"atto-tx-plan-v1\0");
        h.update(domain);
        h.update(tenant);
        h.update(transaction);
        h.update([participants.len() as u8]);
        for p in &participants {
            h.update(p.id);
            h.update(p.epoch.to_be_bytes());
            h.update(p.intent);
        }
        Ok(Self { domain, digest: h.finalize().into(), participants })
    }

    pub fn digest(&self) -> Value {
        self.digest
    }

    pub fn decision_value(&self, decision: Decision) -> Value {
        let mut h = Sha256::new();
        h.update(b"atto-tx-decision-v1\0");
        h.update(self.digest);
        h.update([match decision { Decision::Commit => 1, Decision::Abort => 2 }]);
        h.finalize().into()
    }

    /// Structural equality of complete trusted prepare evidence, not authentication.
    pub fn check_prepares(&self, receipts: &[Prepared]) -> Result<(), BindingError> {
        if receipts.len() != self.participants.len() || receipts.iter().any(|r| r.plan_digest != self.digest) {
            return Err(BindingError::IncompletePrepare);
        }
        let mut ordered: Vec<_> = receipts.iter().map(|r| r.participant).collect();
        ordered.sort_by_key(|p| p.id);
        if ordered != self.participants {
            return Err(BindingError::IncompletePrepare);
        }
        Ok(())
    }

    /// Validate agreement evidence for this exact transaction and decision.
    /// Does not authorize a resource mutation or establish current leadership.
    pub fn certify(
        &self, roster: &Roster, ballot: u64, decision: Decision,
        trusted_prepares: &[Prepared], votes: &[AcceptVote],
    ) -> Result<Certificate, BindingError> {
        if roster.domain != self.domain {
            return Err(BindingError::WrongDomain);
        }
        if decision == Decision::Commit {
            self.check_prepares(trusted_prepares)?;
        }
        roster.certify(ballot, self.decision_value(decision), votes)
            .map_err(BindingError::Quorum)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn parts() -> Vec<Participant> {
        [(1, 1), (2, (1u64 << 53) + 1), (3, u64::MAX)]
            .into_iter().map(|(i, epoch)| Participant { id: [i; 16], epoch, intent: [i + 10; 32] }).collect()
    }
    fn plan(tenant: u8, tx: u8, parts: Vec<Participant>) -> Plan {
        Plan::new([1; 16], [tenant; 16], [tx; 16], parts).unwrap()
    }
    fn receipts(p: &Plan) -> Vec<Prepared> {
        parts().into_iter().map(|participant| Prepared {plan_digest:p.digest(),participant}).collect()
    }
    fn hex(bytes: Value) -> String {
        bytes.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join("")
    }

    #[test]
    fn fixed_wire_goldens_and_order() {
        let p = plan(2, 3, parts());
        assert_eq!(hex(p.digest()), "a9dc0d8a7463981817c6c1a8a82dd9c0f3640c02d3ab33fe6aa8c83f6534ecb2");
        assert_eq!(hex(p.decision_value(Decision::Commit)), "6be96314ee73f01db5dab9a80ce3e01fda51d1866e7591f4a07eb530a3adfd1d");
        assert_eq!(hex(p.decision_value(Decision::Abort)), "99ba34bb2057b86135ec71e402405495134979933f0ff6628e53b914c358fca2");
        let mut reversed = parts(); reversed.reverse();
        assert_eq!(p.digest(), plan(2, 3, reversed).digest());
        let mut duplicate = parts(); duplicate[1].id = duplicate[0].id;
        assert!(Plan::new([1;16],[2;16],[3;16],duplicate).is_err());
        let mut zero = parts(); zero[0].epoch=0;
        assert!(Plan::new([1;16],[2;16],[3;16],zero).is_err());
        assert!(Plan::new([1;16],[2;16],[3;16],Vec::new()).is_err());
    }

    #[test]
    fn signed_quorum_and_all_prepare_sets_are_distinct() {
        let p=plan(2,3,parts());
        for n in [3u8,5] {
            let keys:Vec<_>=(1..=n).map(|i| SigningKey::from_bytes(&[i;32])).collect();
            let entries:Vec<_>=keys.iter().enumerate().map(|(i,k)| ([(i+1) as u8;16],k.verifying_key().to_bytes())).collect();
            let roster=Roster::new([1;16],&entries).unwrap();
            let value=p.decision_value(Decision::Commit);
            let ballot=u64::MAX;
            let votes:Vec<_>=keys.iter().enumerate().map(|(i,k)| {
                let signer=[(i+1) as u8;16];
                AcceptVote { signer, ballot, value, signature:k.sign(&roster.accept_message(signer,ballot,value)).to_bytes() }
            }).collect();
            for mask in 0..(1usize<<n) {
                let selected:Vec<_>=votes.iter().enumerate().filter(|(i,_)|mask&(1<<i)!=0).map(|(_,v)|*v).collect();
                for prepared in 0..8 {
                    let receipts:Vec<_>=receipts(&p).into_iter().enumerate().filter(|(i,_)|prepared&(1<<i)!=0).map(|(_,p)|p).collect();
                    assert_eq!(p.certify(&roster,ballot,Decision::Commit,&receipts,&selected).is_ok(),
                        selected.len()>usize::from(n)/2 && prepared==7);
                }
            }
            let good=&votes[..usize::from(n)/2+1];
            assert!(p.certify(&roster,ballot,Decision::Commit,&receipts(&p),good).is_ok());
            let mut dup=receipts(&p);dup[1]=dup[0];
            assert!(p.certify(&roster,ballot,Decision::Commit,&dup,good).is_err());
            let mut stale=receipts(&p);stale[1].participant.epoch-=1;
            assert!(p.certify(&roster,ballot,Decision::Commit,&stale,good).is_err());
            assert!(plan(4,3,parts()).certify(&roster,ballot,Decision::Commit,&receipts(&p),good).is_err());
            assert!(plan(2,4,parts()).certify(&roster,ballot,Decision::Commit,&receipts(&p),good).is_err());
            assert!(p.certify(&roster,ballot,Decision::Abort,&[],good).is_err());
            let mut foreign=receipts(&p);foreign[0].plan_digest=plan(2,4,parts()).digest();
            assert!(p.certify(&roster,ballot,Decision::Commit,&foreign,good).is_err());
            let other=Roster::new([4;16],&entries).unwrap();
            assert_eq!(p.certify(&other,ballot,Decision::Commit,&receipts(&p),good),Err(BindingError::WrongDomain));
            let value=p.decision_value(Decision::Abort);
            let abort:Vec<_>=keys.iter().enumerate().map(|(i,k)|{
                let signer=[(i+1) as u8;16];
                AcceptVote{signer,ballot,value,signature:k.sign(&roster.accept_message(signer,ballot,value)).to_bytes()}
            }).collect();
            assert!(p.certify(&roster,ballot,Decision::Abort,&[],&abort).is_ok());
        }
        println!("320 combinations of independent quorum and participant preparation subsets");
    }
}

#[cfg(test)]
mod durable_composition;

pub mod signed_prepare;
