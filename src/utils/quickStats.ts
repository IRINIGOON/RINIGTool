export type QuickStatCategory = "Currency" | "Stats" | "Unlock";

export interface QuickStatHit {
  path: (string | number)[];
  pathLabel: string;
  key: string;
  category: QuickStatCategory;
  value: number | boolean;
  valueType: "number" | "boolean";
}

const CURRENCY_SUBSTRINGS = [
  "gold",
  "money",
  "coin",
  "yen",
  "cash",
  "currency",
  "credit",
  "gem",
  "diamond",
  "crystal",
  "gil",
  "zeny",
  "wallet",
  "fund",
  "所持金",
  "お金",
  "通貨",
];

const STAT_SUBSTRINGS = [
  "stamina",
  "energy",
  "level",
  "attack",
  "defense",
  "luck",
  "point",
  "score",
  "skill",
  "mana",
  "heart",
  "life",
  "ammo",
  "power",
  "love",
  "affection",
  "favor",
  "trust",
  "lust",
  "lewd",
  "key",
  "biomass",
  "体力",
  "経験値",
  "好感度",
];

// Short abbreviations matched strictly on word/camelCase token boundaries so
// "index" does NOT match "dex" and "speed" does NOT match "sp".
const STAT_EXACT_TOKENS = new Set([
  "hp",
  "mhp",
  "maxhp",
  "mp",
  "mmp",
  "maxmp",
  "sp",
  "xp",
  "exp",
  "lv",
  "lvl",
  "atk",
  "def",
  "str",
  "agi",
  "dex",
  "mat",
  "mdf",
  "vit",
  "luk",
]);

const UNLOCK_SUBSTRINGS = [
  "unlock",
  "gallery",
  "replay",
  "ending",
  "achievement",
  "回想",
  "解放",
];

const UNLOCK_EXACT_TOKENS = new Set(["cg", "scene", "clear"]);

function tokenizeKey(key: string): string[] {
  // Split camelCase, PascalCase, underscores, hyphens, dots, and digits
  return key
    .replace(/([a-z])([A-Z])/g, "$1_$2")
    .replace(/([A-Z]+)([A-Z][a-z])/g, "$1_$2")
    .toLowerCase()
    .split(/[^a-z0-9\u3040-\u9fff]+/)
    .filter(Boolean);
}

export function classifyQuickKey(key: string): QuickStatCategory | null {
  const k = key.toLowerCase();
  if (CURRENCY_SUBSTRINGS.some((w) => k.includes(w))) return "Currency";

  const tokens = tokenizeKey(key);
  if (
    STAT_SUBSTRINGS.some((w) => k.includes(w)) ||
    tokens.some((t) => STAT_EXACT_TOKENS.has(t))
  ) {
    return "Stats";
  }
  if (
    UNLOCK_SUBSTRINGS.some((w) => k.includes(w)) ||
    tokens.some((t) => UNLOCK_EXACT_TOKENS.has(t))
  ) {
    return "Unlock";
  }
  return null;
}

function isEasySave3PrimitiveWrapper(
  node: unknown
): node is { __type: string; value: number | boolean } {
  if (!node || typeof node !== "object" || Array.isArray(node)) return false;
  const obj = node as Record<string, unknown>;
  return (
    typeof obj.__type === "string" &&
    "value" in obj &&
    (typeof obj.value === "number" || typeof obj.value === "boolean")
  );
}

export function extractQuickStatsFromJson(
  root: unknown,
  maxHits = 120
): QuickStatHit[] {
  const hits: QuickStatHit[] = [];

  function walk(node: unknown, path: (string | number)[], depth: number) {
    if (hits.length >= maxHits || depth > 6 || node === null || node === undefined) {
      return;
    }
    if (Array.isArray(node)) {
      const cap = Math.min(node.length, 40);
      for (let i = 0; i < cap && hits.length < maxHits; i++) {
        walk(node[i], [...path, i], depth + 1);
      }
      return;
    }
    if (typeof node === "object") {
      for (const [k, v] of Object.entries(node as Record<string, unknown>)) {
        if (hits.length >= maxHits) break;
        const nextPath = [...path, k];

        // Unity Easy Save 3 wrapper: { "playerGold": { "__type": "int", "value": 12025 } }
        if (isEasySave3PrimitiveWrapper(v)) {
          const cat = classifyQuickKey(k);
          if (cat) {
            const valPath = [...nextPath, "value"];
            hits.push({
              path: valPath,
              pathLabel: nextPath
                .map((seg) => (typeof seg === "number" ? `[${seg}]` : seg))
                .join(".")
                .replace(/\.\[/g, "["),
              key: k,
              category: cat,
              value: v.value,
              valueType: typeof v.value === "number" ? "number" : "boolean",
            });
          }
          continue;
        }

        if (typeof v === "number" || typeof v === "boolean") {
          const cat = classifyQuickKey(k);
          if (cat) {
            hits.push({
              path: nextPath,
              pathLabel: nextPath
                .map((seg) => (typeof seg === "number" ? `[${seg}]` : seg))
                .join(".")
                .replace(/\.\[/g, "["),
              key: k,
              category: cat,
              value: v,
              valueType: typeof v === "number" ? "number" : "boolean",
            });
          }
        } else if (v && typeof v === "object") {
          walk(v, nextPath, depth + 1);
        }
      }
    }
  }

  walk(root, [], 0);

  const rank: Record<QuickStatCategory, number> = {
    Currency: 0,
    Stats: 1,
    Unlock: 2,
  };
  hits.sort(
    (a, b) => rank[a.category] - rank[b.category] || a.key.localeCompare(b.key)
  );
  return hits;
}

export function setJsonValueAtPath(
  root: unknown,
  path: (string | number)[],
  newValue: number | boolean
): unknown {
  if (path.length === 0) return newValue;
  const clone = structuredClone(root);
  let cur: any = clone;
  for (let i = 0; i < path.length - 1; i++) {
    cur = cur[path[i]];
    if (cur === null || cur === undefined) return clone;
  }
  cur[path[path.length - 1]] = newValue;
  return clone;
}
