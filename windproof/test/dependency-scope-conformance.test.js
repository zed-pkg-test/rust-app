'use strict';

const test = require('node:test');
const assert = require('node:assert/strict');
const { analyzeProject } = require('../src/core/analyzer');

// Bounded reference: two dependency tables, two distinct package names,
// zero to three assignments per table; repeat only array-table headers.
// The pairwise oracle uses fixture structure, not parser assignment metadata.
function sequences(max){const all=[[]];let layer=[[]];for(let n=1;n<=max;n++){layer=layer.flatMap(s=>[s.concat(0),s.concat(1)]);all.push(...layer)}return all}

function fixtures(){const headers=["[dependencies]","[dev-dependencies]","[build-dependencies]","[[optional-dependencies]]"];const cases=[];for(let a=0;a<headers.length;a++)for(let b=0;b<headers.length;b++){if(a===b&&a!==3)continue;for(const first of sequences(3))for(const second of sequences(3)){const lines=['[package]','org = "example"','name = "atto-app"','version = "1.0.0"'];const events=[];for(const [scope,kind,keys] of [[0,a,first],[1,b,second]]){lines.push(headers[kind]);for(const [i,key] of keys.entries()){const quote=i%2===0?'"':"'";const name=key===0?"example/alpha":"example/beta";events.push({scope,key,line:lines.length});lines.push(quote+name+quote+' = "^'+(i+1)+'"')}}cases.push({text:lines.join("\n")+"\n",events})}}return cases}

function oracle(events){return events.filter((e,i)=>events.slice(0,i).some(p=>p.scope===e.scope&&p.key===e.key)).map(e=>e.line)}

function model(events,mode="correct"){const seen=new Set();const lines=[];for(const e of events){const k=mode==="ignore-scope"?String(e.key):JSON.stringify([e.scope,e.key]);if(mode==="forget")seen.clear();if(seen.has(k)&&mode!=="suppress")lines.push(e.line);seen.add(k)}return lines}

test('bounded dependency scopes agree with independent pairwise oracle', () => {
  const cases = fixtures();
  assert.equal(cases.length, 2925);
  const detected = { 'ignore-scope': 0, forget: 0, suppress: 0 };
  for (const { text, events } of cases) {
    const expected = oracle(events);
    assert.deepEqual(model(events), expected);
    const result = analyzeProject({
      root: '/fixture/atto-app', rootName: 'atto-app',
      manifestText: text, lockText: null, hasModules: true,
      cli: { available: false, reason: 'workspace-untrusted' }
    });
    assert.equal(result.findings.filter(f => f.id === 'manifest-parse').length, 0);
    const diagnostics = result.findings.filter(f => f.id === 'dependency-duplicate');
    assert.ok(diagnostics.every(f => f.severity === 'error' && f.file === 'manifest'));
    assert.deepEqual(diagnostics.map(f => f.line).sort((a, b) => a - b), expected, text);
    for (const mode of Object.keys(detected)) {
      if (JSON.stringify(model(events, mode)) !== JSON.stringify(expected)) detected[mode]++;
    }
  }
  assert.deepEqual(detected, {"ignore-scope":2314,"forget":2600,"suppress":2600});
});
