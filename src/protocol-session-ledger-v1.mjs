// Host-only authority ledger. One JS agent; operations do not suspend.
// Caller supplies trusted protocol names and serializes cross-agent access.
// Not compiler lowering, transport authentication or guest execution.
const validName = value => typeof value === 'string' && value.length > 0;
const maxLimit = (1n << 64n) - 1n;
export class ProtocolSessionLedgerV1 {
  #rules = new Map();
  #live = new Map();
  #initial; #terminal; #capacity; #limit;
  #generation = 1n; #issued = 0n; #retired = false;
  constructor(initial, terminal, capacity, limit, graph) {
    if (!validName(initial) || !validName(terminal) || initial === terminal ||
        !Number.isInteger(capacity) || capacity < 1 || capacity > 256 ||
        typeof limit !== 'bigint' || limit < 1n || limit > maxLimit ||
        !Array.isArray(graph) || graph.length > 256) throw new TypeError('invalid bounds');
    this.#initial = initial; this.#terminal = terminal;
    this.#capacity = capacity; this.#limit = limit;
    for (const entry of graph) {
      if (!entry || typeof entry !== 'object') throw new TypeError('invalid rule');
      const {from, request, to, reply} = entry;
      if (![from, request, to, reply].every(validName) || from === terminal) throw new TypeError('invalid rule');
      let requests = this.#rules.get(from);
      if (!requests) { requests = new Map(); this.#rules.set(from, requests); }
      if (requests.has(request)) throw new TypeError('duplicate rule');
      requests.set(request, Object.freeze({to, reply}));
    }
  }
  open() {
    if (this.#retired || this.#live.size >= this.#capacity || this.#issued >= this.#limit) return null;
    const h = Object.freeze({session: this.#issued + 1n, generation: this.#generation, state: this.#initial});
    this.#live.set(h, {phase: 'owned', ordinal: 0n});
    this.#issued += 1n;
    return h;
  }
  prepare(handle, request) {
    const slot = this.#live.get(handle);
    if (!slot || slot.phase !== 'owned' || !validName(request)) return null;
    const rule = this.#rules.get(handle.state)?.get(request);
    if (!rule) return null;
    if (slot.ordinal >= this.#limit) { this.#live.delete(handle); return null; }
    const p = Object.freeze({session: handle.session, generation: handle.generation, ordinal: slot.ordinal + 1n});
    this.#live.set(p, {phase: 'prepared', ordinal: p.ordinal, rule});
    this.#live.delete(handle);
    return p;
  }
  #advance(p, from, to) {
    const slot = this.#live.get(p);
    if (!slot || slot.phase !== from) return false;
    slot.phase = to;
    return true;
  }
  admit(p) { return this.#advance(p, 'prepared', 'admitted'); }
  commit(p) { return this.#advance(p, 'admitted', 'committed'); }
  reply(p, type) {
    const slot = this.#live.get(p);
    if (!slot || slot.phase !== 'committed' || type !== slot.rule.reply) return null;
    const h = Object.freeze({session: p.session, generation: p.generation, state: slot.rule.to});
    this.#live.set(h, {phase: 'owned', ordinal: slot.ordinal});
    this.#live.delete(p);
    return h;
  }
  cancel_outcome(p) {
    const slot = this.#live.get(p);
    if (!slot || slot.phase === 'owned') return 'REJECTED';
    const outcome = slot.phase === 'prepared' ? 'NOT_ADMITTED' :
      slot.phase === 'admitted' ? 'OUTCOME_UNKNOWN' : 'COMMITTED';
    this.#live.delete(p);
    return outcome;
  }
  cancel(p) { return this.cancel_outcome(p) !== 'REJECTED'; }
  abort(h) {
    if (this.#live.get(h)?.phase !== 'owned') return false;
    return this.#live.delete(h);
  }
  complete(h) {
    if (this.#live.get(h)?.phase !== 'owned' || h.state !== this.#terminal) return false;
    return this.#live.delete(h);
  }
  restart() {
    this.#live.clear();
    if (this.#retired || this.#generation >= this.#limit) { this.#retired = true; return false; }
    this.#generation += 1n; this.#issued = 0n;
    return true;
  }
}
