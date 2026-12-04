// What a row gives (a route part with style "reward"), with an icon per kind before its name,
// coloured by kind (owner, 2026-12-04: "pls add the icons", after Celteron's campaign route,
// whose icons these follow). The kind comes from the reward's own words: "Res Ring + Rune" is a
// ring and a rune. scripts/rewards.test.mjs checks that every reward in data/routes has one.

export type RewardKind =
  | 'skill' | 'support' | 'spirit' | 'ring' | 'amulet' | 'flask' | 'charm' | 'rune' | 'jewel'
  | 'currency' | 'boon' | 'town' | 'gear' | 'quest';

/** First match wins: "Res Ring" is a ring before it is a resistance, "Jeweller's Orb" an orb. */
const KINDS: [RewardKind, RegExp][] = [
  ['support', /support/i],
  ['spirit', /spirit gem/i],
  ['skill', /skill|\bgem\b/i],
  ['ring', /\bring\b/i],
  ['amulet', /amulet/i],
  ['flask', /flask/i],
  ['charm', /^charm$/i],
  ['rune', /\brunes?\b/i],
  ['jewel', /^jewel$/i],
  ['currency', /\borb\b|exalt|regal|gold/i],
  // Kept for good: points, resistances, life, mana, spirit, a slot, a buff.
  ['boon', /^\+|passive|weapon set|ascendancy|\bres\b|permanent|stats|buff/i],
  ['town', /bench|hideout|anvil/i],
  ['gear', /^rare\b/i],
  ['quest', /map|barya|key|tusks|essence|idol|ultimatum|verisium|ruby|\bfin\b|core|pearl/i],
];

export function rewardKind(text: string): RewardKind | null {
  return KINDS.find(([, pattern]) => pattern.test(text))?.[0] ?? null;
}

/** "Skill+Support" and "Rune + Orb" are two rewards; "+10% Cold Res" and "Gold + loot" one. */
export function rewardPieces(text: string): { text: string; kind: RewardKind | null }[] {
  return text.split(/\s*\+\s*(?=[A-Z])|(?<=[a-z])\+(?=[A-Z])/).map((piece) => ({ text: piece, kind: rewardKind(piece) }));
}

const GEM = '<path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z"/><path d="M12 3v18M4 7.5l16 9M20 7.5l-16 9" stroke-width="1"/>';
/** 24×24 line drawings, after Celteron's (github.com/Celteron/poe2-campaign-route, MIT). */
const ICONS: Record<RewardKind, string> = {
  skill: GEM,
  support: GEM,
  spirit: GEM,
  ring: '<circle cx="12" cy="14.5" r="6"/><path d="M9.5 6.5L12 3l2.5 3.5z"/>',
  amulet: '<path d="M5 3c0 5.5 3 8.5 7 8.5S19 8.5 19 3"/><circle cx="12" cy="16" r="4.5"/>',
  flask: '<path d="M9.5 3h5M10 3v6l-5 9a2 2 0 0 0 1.8 3h10.4a2 2 0 0 0 1.8-3l-5-9V3M7.5 15h9"/>',
  charm: '<path d="M12 3v3"/><path d="M12 6l6 3v5c0 3.5-2.7 6-6 7-3.3-1-6-3.5-6-7V9z"/>',
  rune: '<path d="M12 3l7 9-7 9-7-9z"/><path d="M12 7.5v9M9.5 10.5l2.5 2 2.5-2"/>',
  jewel: '<path d="M6.5 4h11L21 9l-9 12L3 9zM3 9h18M9 9l3 12 3-12"/>',
  currency: '<circle cx="12" cy="12" r="8.5"/><path d="M8.5 9.5a4 4 0 0 1 4-2.5"/>',
  boon: '<path class="solid" d="M12 3l2.7 5.6 6.1.8-4.4 4.3 1 6.1L12 17l-5.4 2.8 1-6.1-4.4-4.3 6.1-.8z"/>',
  town: '<path d="M3 11l9-7 9 7M5 9.5V20h14V9.5M10 20v-6h4v6"/>',
  gear: '<path d="M8 4l4 2 4-2 4 3-2 4h-2v9H8v-9H6L4 7z"/>',
  quest: '<circle cx="8" cy="12" r="4"/><path d="M12 12h9M17 12v3M20 12v3"/>',
};

/** The reward on the right of a row: each piece its icon and name, in its kind's colour; the
 *  "+" between two pieces in the row's grey. */
export function rewardNodes(text: string): (HTMLElement | string)[] {
  return rewardPieces(text).flatMap(({ text: name, kind }, i) => {
    const piece = document.createElement('span');
    piece.className = kind ? `reward rw-${kind}` : 'reward';
    // Our own constant markup; the name goes in as text.
    if (kind) piece.innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true">${ICONS[kind]}</svg>`;
    piece.append(name);
    return i === 0 ? [piece] : [' + ', piece];
  });
}
