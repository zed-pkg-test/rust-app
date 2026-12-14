# Connected-peer broker qualification

Source-free companion to the existing tenant socket isolation registry. Run `z3 formal/connected-peer-broker-v1.smt2`; expected three UNSAT safety queries then two SAT queries (non-vacuity and negative mutation). The exact model blob `4deffb2d1b204fabf289c051aeb92399d6575029` was executed with Z3 4.13.3.0 locally. The model is deliberately small and assumes trusted classification, authentication, epoch and peer observation. It does not establish OS routing or lack of pre-publication network effects.

The registry `contracts/connected-peer-broker-conformance-v1.json` defines ten concrete future compiled-guest qualification targets. Backends must map to actual capability and deployment profiles; unsupported direct socket features must deny or be explicitly recorded unsupported, not silently pass. All 12 backend statuses are NOT_EXECUTED. No compiler implementation or production guarantee is claimed.
