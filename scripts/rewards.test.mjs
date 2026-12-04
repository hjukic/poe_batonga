// The rewards' icons (src/rewards.ts): every reward in the route files gets a kind, so a new
// reward cannot show without its icon unnoticed.
import { readFile, readdir } from 'node:fs/promises';
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import ts from 'typescript';

const source = await readFile(new URL('../src/rewards.ts', import.meta.url), 'utf8');
const { outputText } = ts.transpileModule(source, { compilerOptions: { target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext } });
const { rewardKind, rewardPieces } = await import(`data:text/javascript;base64,${Buffer.from(outputText).toString('base64')}`);

const rewards = new Set();
for (const name of await readdir(new URL('../data/routes/', import.meta.url))) {
  if (!name.endsWith('.json')) continue;
  const route = JSON.parse(await readFile(new URL(`../data/routes/${name}`, import.meta.url), 'utf8'));
  for (const step of route.steps) for (const part of step.parts ?? []) if (part.style === 'reward') rewards.add(part.text);
}

test('every reward in the route files has an icon', () => {
  const without = [...rewards].flatMap((text) => rewardPieces(text).filter((p) => !p.kind).map((p) => `${text}: "${p.text}"`));
  assert.deepEqual(without, [], 'add a pattern to KINDS in src/rewards.ts');
});

test('the kinds read the way the game names things', () => {
  const kinds = (text) => rewardPieces(text).map((p) => p.kind);
  assert.deepEqual(kinds('Skill+Support'), ['skill', 'support']);
  assert.deepEqual(kinds('Res Ring + Rune'), ['ring', 'rune']);
  assert.deepEqual(kinds('Rune + Orb'), ['rune', 'currency']);
  assert.deepEqual(kinds('Ultimatum + Gem'), ['quest', 'skill']);
  assert.deepEqual(kinds('+10% Cold Res'), ['boon']);
  assert.deepEqual(kinds('Gold + loot'), ['currency']);
  assert.equal(rewardKind("Jeweller's Orb"), 'currency');
  assert.equal(rewardKind('Spirit Gem'), 'spirit');
  assert.equal(rewardKind('+30 Spirit'), 'boon');
  assert.equal(rewardKind('Ruby/Topaz Ring'), 'ring');
  assert.equal(rewardKind('Flame Ruby'), 'quest');
  assert.equal(rewardKind('Verisium Anvil'), 'town');
  assert.equal(rewardKind('2 Weapon Set Points'), 'boon');
  assert.equal(rewardKind('Something new'), null);
});
