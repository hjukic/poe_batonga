#!/usr/bin/env node
// Compare unrewarded route objectives with the game's QuestRewards and QuestRewardOffers dumps.
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';

const dump = process.argv[2];
if (!dump) {
  console.error('usage: node scripts/quest-reward-audit.mjs <dump-tables folder>');
  process.exit(2);
}
const table = (name) => JSON.parse(readFileSync(join(dump, 'data/balance', `${name}.datc64.json`)));
const rewards = table('questrewards');
const offers = table('questrewardoffers');
const questOffers = new Map();
for (const offer of offers) {
  const items = rewards.filter((reward) => reward.RewardOffer?.Id === offer.Id)
    .map((reward) => reward.Reward?.Id).filter(Boolean);
  if (items.length) questOffers.set(offer.QuestKey?.Id, items);
}
const root = new URL('../data/routes/', import.meta.url);
let count = 0;
console.log('| Row | QuestRewards check |');
console.log('|---|---|');
for (const file of readdirSync(root).sort()) {
  const route = JSON.parse(readFileSync(new URL(file, root)));
  for (const step of route.steps) {
    if (step.kind !== 'objective' || step.parts?.some((part) => part.style === 'reward')) continue;
    count++;
    const linked = [...new Set((step.screen ?? []).map((s) => s.quest).filter((q) => questOffers.has(q)))];
    const check = linked.length
      ? `Quest offer exists (${linked.join(', ')}); the table does not place it at this row`
      : "none in the game's QuestRewards table for this row";
    console.log(`| ${file} / ${step.id} | ${check} |`);
  }
}
console.error(`${count} objective rows without a reward part`);
