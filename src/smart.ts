/** Content detectors and pure transforms behind the context-aware actions
 * (calculator, unit conversion, colour preview, JSON, Base64 / URL codecs,
 * identifier case conversion, file paths, e-mail addresses). */

// ---------------------------------------------------------------------------
// Arithmetic
// ---------------------------------------------------------------------------

/** Evaluate a plain arithmetic expression without `eval`. Returns null when
 * the text is not an expression or cannot be evaluated. */
export function evalArithmetic(raw: string): number | null {
  let s = raw.trim();
  s = s.replace(/^[=＝]\s*/, "");
  if (!s || s.length > 120) return null;
  s = s
    .replace(/[×✕✖＊]/g, "*")
    .replace(/[÷➗／]/g, "/")
    .replace(/（/g, "(")
    .replace(/）/g, ")")
    .replace(/，/g, ",")
    .replace(/＋/g, "+")
    .replace(/[－—]/g, "-")
    .replace(/％/g, "%");
  // Thousands separators: 1,000,000 -> 1000000
  s = s.replace(/(\d),(?=\d{3}(\D|$))/g, "$1");
  if (!/^[0-9+\-*/^().%\s]+$/.test(s)) return null;
  if (!/\d/.test(s)) return null;
  // Dates like 2026-12-31 are not arithmetic expressions.
  if (/^\d{4}[-/]\d{1,2}[-/]\d{1,2}$/.test(s.trim())) return null;
  // Phone-like digit groups (138-0013-8000) are not arithmetic either.
  if (/^\d{3,4}(-\d{3,4}){2,}$/.test(s.trim().replace(/\s+/g, ""))) return null;
  // Require at least one real operator so bare numbers don't trigger "计算".
  if (!/[+\-*/^]/.test(s) && !/\d\s*%/.test(s)) return null;
  // Must contain something besides a leading sign + number (e.g. "-5" is not a calc).
  if (/^[+-]?\d+(\.\d+)?$/.test(s.trim())) return null;

  let i = 0;
  const peek = () => s[i];
  const skipWs = () => {
    while (i < s.length && /\s/.test(s[i])) i++;
  };

  const parseExpr = (): number | null => {
    let left = parseTerm();
    if (left === null) return null;
    for (;;) {
      skipWs();
      const c = peek();
      if (c === "+" || c === "-") {
        i++;
        const right = parseTerm();
        if (right === null) return null;
        left = c === "+" ? left + right : left - right;
      } else {
        return left;
      }
    }
  };

  const parseTerm = (): number | null => {
    let left = parsePower();
    if (left === null) return null;
    for (;;) {
      skipWs();
      const c = peek();
      if (c === "*" || c === "/") {
        i++;
        const right = parsePower();
        if (right === null) return null;
        if (c === "/" && right === 0) return null;
        left = c === "*" ? left * right : left / right;
      } else {
        return left;
      }
    }
  };

  const parsePower = (): number | null => {
    const base = parseUnary();
    if (base === null) return null;
    skipWs();
    if (peek() === "^") {
      i++;
      const exp = parsePower();
      if (exp === null) return null;
      return Math.pow(base, exp);
    }
    return base;
  };

  const parseUnary = (): number | null => {
    skipWs();
    const c = peek();
    if (c === "-" || c === "+") {
      i++;
      const v = parseUnary();
      if (v === null) return null;
      return c === "-" ? -v : v;
    }
    return parsePostfix();
  };

  const parsePostfix = (): number | null => {
    let v = parsePrimary();
    if (v === null) return null;
    for (;;) {
      skipWs();
      if (peek() === "%") {
        i++;
        v = v / 100;
      } else {
        return v;
      }
    }
  };

  const parsePrimary = (): number | null => {
    skipWs();
    const c = peek();
    if (c === "(") {
      i++;
      const v = parseExpr();
      if (v === null) return null;
      skipWs();
      if (peek() !== ")") return null;
      i++;
      return v;
    }
    const m = /^\d+(\.\d+)?|^\.\d+/.exec(s.slice(i));
    if (!m) return null;
    i += m[0].length;
    return Number(m[0]);
  };

  const value = parseExpr();
  if (value === null) return null;
  skipWs();
  if (i !== s.length) return null;
  if (!Number.isFinite(value)) return null;
  return value;
}

/** Compact number formatting for results: trims floating point noise. */
export function formatNumber(n: number): string {
  if (!Number.isFinite(n)) return String(n);
  if (n === 0) return "0";
  const abs = Math.abs(n);
  if (abs >= 1e15 || abs < 1e-6) {
    return n
      .toExponential(6)
      .replace(/\.?0+e/, "e")
      .replace("e+", "e");
  }
  const rounded = Math.round(n * 1e6) / 1e6;
  if (Number.isInteger(rounded)) return String(rounded);
  return String(rounded);
}

// ---------------------------------------------------------------------------
// Unit conversion
// ---------------------------------------------------------------------------

type UnitCat = "length" | "mass" | "data" | "time" | "volume";

interface UnitInfo {
  cat: UnitCat | "temp";
  /** Factor to the category's base unit (length: m, mass: kg, data: byte, time: s, volume: L). */
  factor?: number;
  temp?: "c" | "f" | "k";
}

const UNITS: Record<string, UnitInfo> = {};

function addUnit(cat: UnitCat, factor: number, names: string[]) {
  for (const name of names) UNITS[name.toLowerCase()] = { cat, factor };
}

addUnit("length", 0.001, ["mm", "millimeter", "millimeters", "millimetre", "millimetres", "毫米"]);
addUnit("length", 0.01, ["cm", "centimeter", "centimeters", "centimetre", "centimetres", "厘米", "公分"]);
addUnit("length", 1, ["m", "meter", "meters", "metre", "metres", "米", "公尺"]);
addUnit("length", 1000, ["km", "kilometer", "kilometers", "kilometre", "kilometres", "千米", "公里"]);
addUnit("length", 0.0254, ["in", "inch", "inches", "英寸"]);
addUnit("length", 0.3048, ["ft", "foot", "feet", "英尺"]);
addUnit("length", 0.9144, ["yd", "yard", "yards", "码"]);
addUnit("length", 1609.344, ["mi", "mile", "miles", "英里"]);

addUnit("mass", 1e-6, ["mg", "milligram", "milligrams", "毫克"]);
addUnit("mass", 0.001, ["g", "gram", "grams", "克"]);
addUnit("mass", 1, ["kg", "kilogram", "kilograms", "千克", "公斤"]);
addUnit("mass", 1000, ["t", "ton", "tons", "tonne", "tonnes", "吨"]);
addUnit("mass", 0.028349523125, ["oz", "ounce", "ounces", "盎司"]);
addUnit("mass", 0.45359237, ["lb", "lbs", "pound", "pounds", "磅"]);
addUnit("mass", 0.5, ["斤"]);
addUnit("mass", 0.05, ["两"]);

for (const name of ["c", "°c", "℃", "摄氏度", "摄氏"]) UNITS[name] = { cat: "temp", temp: "c" };
for (const name of ["f", "°f", "℉", "华氏度", "华氏"]) UNITS[name] = { cat: "temp", temp: "f" };
for (const name of ["k", "°k", "开尔文", "开"]) UNITS[name] = { cat: "temp", temp: "k" };

addUnit("data", 1, ["b", "byte", "bytes", "字节"]);
addUnit("data", 1024, ["kb", "kib", "千字节"]);
addUnit("data", 1024 ** 2, ["mb", "mib", "兆字节"]);
addUnit("data", 1024 ** 3, ["gb", "gib", "吉字节"]);
addUnit("data", 1024 ** 4, ["tb", "tib", "太字节"]);
addUnit("data", 1024 ** 5, ["pb", "pib", "拍字节"]);

addUnit("time", 0.001, ["ms", "毫秒"]);
addUnit("time", 1, ["s", "sec", "secs", "second", "seconds", "秒"]);
addUnit("time", 60, ["min", "mins", "minute", "minutes", "分钟", "分"]);
addUnit("time", 3600, ["h", "hr", "hrs", "hour", "hours", "小时", "时"]);
addUnit("time", 86400, ["day", "days", "天", "日"]);
addUnit("time", 604800, ["week", "weeks", "周", "星期", "礼拜"]);

addUnit("volume", 0.001, ["ml", "milliliter", "milliliters", "millilitre", "millilitres", "毫升"]);
addUnit("volume", 1, ["l", "liter", "liters", "litre", "litres", "升"]);

/** Chinese unit words that can be followed directly by "等于多少" etc. */
function lookupUnit(token: string): UnitInfo | null {
  const key = token.trim().toLowerCase();
  return UNITS[key] ?? null;
}

function tempToC(v: number, from: "c" | "f" | "k"): number {
  if (from === "c") return v;
  if (from === "f") return ((v - 32) * 5) / 9;
  return v - 273.15;
}

function tempFromC(v: number, to: "c" | "f" | "k"): number {
  if (to === "c") return v;
  if (to === "f") return (v * 9) / 5 + 32;
  return v + 273.15;
}

export interface ConversionResult {
  value: number;
  text: string;
}

const CONVERT_RE = new RegExp(
  "^\\s*([+-]?\\d+(?:\\.\\d+)?)\\s*([A-Za-z°℃℉μ\\u4e00-\\u9fff]+)\\s*" +
    "(?:(?:to|into|in|as|->|→|=>|=|换算(?:成|为)?|转换(?:成|为)?|转成|等于|是|合|多少)\\s*)+" +
    "([A-Za-z°℃℉μ\\u4e00-\\u9fff]+)\\s*[?？]?\\s*$",
  "i",
);

/** Parse "100 kg to lb", "37°C 等于多少 华氏度" etc. */
export function convertUnits(raw: string): ConversionResult | null {
  const m = CONVERT_RE.exec(raw.trim());
  if (!m) return null;
  const amount = Number(m[1]);
  const from = lookupUnit(m[2]);
  const to = lookupUnit(m[3]);
  if (!from || !to || from.cat !== to.cat) return null;

  let value: number;
  if (from.cat === "temp") {
    value = tempFromC(tempToC(amount, from.temp!), to.temp!);
  } else {
    value = (amount * from.factor!) / to.factor!;
  }
  if (!Number.isFinite(value)) return null;
  const text = `${formatNumber(amount)} ${m[2]} = ${formatNumber(value)} ${m[3]}`;
  return { value, text };
}

// ---------------------------------------------------------------------------
// Colour preview
// ---------------------------------------------------------------------------

export interface ColorResult {
  /** CSS colour for the swatch (hex or rgba). */
  css: string;
  /** Canonical #rrggbb (or #rrggbbaa when translucent). */
  hex: string;
  rgb: string;
  hsl: string;
}

function rgbToHsl(r: number, g: number, b: number): [number, number, number] {
  const rn = r / 255;
  const gn = g / 255;
  const bn = b / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const l = (max + min) / 2;
  let h = 0;
  let s = 0;
  if (max !== min) {
    const d = max - min;
    s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
    switch (max) {
      case rn:
        h = (gn - bn) / d + (gn < bn ? 6 : 0);
        break;
      case gn:
        h = (bn - rn) / d + 2;
        break;
      default:
        h = (rn - gn) / d + 4;
    }
    h /= 6;
  }
  return [Math.round(h * 360), Math.round(s * 100), Math.round(l * 100)];
}

const hex2 = (n: number) => Math.max(0, Math.min(255, Math.round(n))).toString(16).padStart(2, "0");

function buildColor(r: number, g: number, b: number, a = 1): ColorResult {
  const rr = Math.max(0, Math.min(255, Math.round(r)));
  const gg = Math.max(0, Math.min(255, Math.round(g)));
  const bb = Math.max(0, Math.min(255, Math.round(b)));
  const alpha = Math.max(0, Math.min(1, a));
  const hex = `#${hex2(rr)}${hex2(gg)}${hex2(bb)}${alpha < 1 ? hex2(alpha * 255) : ""}`;
  const [h, s, l] = rgbToHsl(rr, gg, bb);
  return {
    css: alpha < 1 ? `rgba(${rr}, ${gg}, ${bb}, ${Number(alpha.toFixed(3))})` : `rgb(${rr}, ${gg}, ${bb})`,
    hex,
    rgb: alpha < 1 ? `rgba(${rr}, ${gg}, ${bb}, ${Number(alpha.toFixed(3))})` : `rgb(${rr}, ${gg}, ${bb})`,
    hsl: `hsl(${h}, ${s}%, ${l}%)`,
  };
}

/** Parse "#rgb / #rrggbb / #rrggbbaa / 0xrrggbb / rgb()/rgba()". */
export function parseColor(raw: string): ColorResult | null {
  const t = raw.trim();
  if (!t || t.length > 80) return null;

  let m = /^#([0-9a-f]{3}|[0-9a-f]{4}|[0-9a-f]{6}|[0-9a-f]{8})$/i.exec(t);
  if (!m) m = /^0x([0-9a-f]{6}|[0-9a-f]{8})$/i.exec(t);
  if (m) {
    let h = m[1];
    if (h.length === 3 || h.length === 4) {
      h = h
        .split("")
        .map((c) => c + c)
        .join("");
    }
    const r = parseInt(h.slice(0, 2), 16);
    const g = parseInt(h.slice(2, 4), 16);
    const b = parseInt(h.slice(4, 6), 16);
    const a = h.length === 8 ? parseInt(h.slice(6, 8), 16) / 255 : 1;
    return buildColor(r, g, b, a);
  }

  m = /^rgba?\(\s*([0-9.]+%?)\s*[, ]\s*([0-9.]+%?)\s*[, ]\s*([0-9.]+%?)(?:\s*[,/]\s*([0-9.]+%?))?\s*\)$/i.exec(
    t,
  );
  if (m) {
    const chan = (v: string) => (v.endsWith("%") ? (parseFloat(v) / 100) * 255 : parseFloat(v));
    const r = chan(m[1]);
    const g = chan(m[2]);
    const b = chan(m[3]);
    let a = 1;
    if (m[4] !== undefined) {
      a = m[4].endsWith("%") ? parseFloat(m[4]) / 100 : parseFloat(m[4]);
    }
    if (![r, g, b, a].every(Number.isFinite)) return null;
    return buildColor(r, g, b, a);
  }
  return null;
}

// ---------------------------------------------------------------------------
// JSON
// ---------------------------------------------------------------------------

/** True when the selection looks like a complete JSON object or array. */
export function isJsonValue(raw: string): boolean {
  const t = raw.trim();
  if (t.length < 2 || t.length > 200000) return false;
  const first = t[0];
  if (first !== "{" && first !== "[") return false;
  try {
    JSON.parse(t);
    return true;
  } catch {
    return false;
  }
}

// ---------------------------------------------------------------------------
// Base64
// ---------------------------------------------------------------------------

const B64_RE = /^[A-Za-z0-9+/]+={0,2}$/;

/** Decode Base64 to UTF-8 text; returns null unless it decodes cleanly to
 * mostly printable text. */
export function decodeBase64(raw: string): string | null {
  const clean = raw.trim().replace(/\s+/g, "");
  if (clean.length < 4 || clean.length > 40000) return null;
  if (!B64_RE.test(clean) || clean.length % 4 !== 0) return null;
  try {
    const bin = atob(clean);
    const bytes = Uint8Array.from(bin, (c) => c.charCodeAt(0));
    const text = new TextDecoder("utf-8", { fatal: true }).decode(bytes);
    if (!text) return null;
    let ctrl = 0;
    let count = 0;
    for (const ch of text) {
      count++;
      const code = ch.codePointAt(0)!;
      if (code < 0x20 && ch !== "\n" && ch !== "\r" && ch !== "\t") ctrl++;
      if (code === 0xfffd) return null;
    }
    if (ctrl > count * 0.1) return null;
    return text;
  } catch {
    return null;
  }
}

/** True when the text is very likely Base64-encoded content. */
export function looksLikeBase64(raw: string): boolean {
  const clean = raw.trim().replace(/\s+/g, "");
  if (clean.length < 8 || clean.length > 40000) return false;
  if (!B64_RE.test(clean) || clean.length % 4 !== 0) return false;
  return decodeBase64(clean) !== null;
}

/** Encode UTF-8 text as Base64. */
export function encodeBase64(raw: string): string {
  const bytes = new TextEncoder().encode(raw);
  let bin = "";
  for (const b of bytes) bin += String.fromCharCode(b);
  return btoa(bin);
}

// ---------------------------------------------------------------------------
// URL encoding
// ---------------------------------------------------------------------------

export function urlEncode(raw: string): string | null {
  const t = raw.trim();
  if (!t || t.length > 8000) return null;
  try {
    const enc = encodeURIComponent(t);
    return enc !== t ? enc : null;
  } catch {
    return null;
  }
}

export function urlDecode(raw: string): string | null {
  const t = raw.trim();
  if (!t || t.length > 8000 || !/%[0-9a-f]{2}/i.test(t)) return null;
  try {
    const dec = decodeURIComponent(t);
    return dec !== t ? dec : null;
  } catch {
    return null;
  }
}

// ---------------------------------------------------------------------------
// Identifier case conversion
// ---------------------------------------------------------------------------

/** Split "fooBar", "foo_bar" or "foo-bar" into lower-case words. */
export function identifierWords(raw: string): string[] | null {
  const t = raw.trim();
  if (!t || t.length > 80 || /[\r\n\s]/.test(t)) return null;
  if (!/^[A-Za-z][A-Za-z0-9_-]*$/.test(t)) return null;
  let parts: string[];
  if (/[_-]/.test(t)) {
    parts = t.split(/[_-]+/).filter(Boolean);
  } else {
    parts = t
      .replace(/([a-z0-9])([A-Z])/g, "$1 $2")
      .replace(/([A-Z]+)([A-Z][a-z])/g, "$1 $2")
      .split(" ");
  }
  if (parts.length < 2) return null;
  if (parts.some((p) => !/^[A-Za-z0-9]+$/.test(p))) return null;
  return parts.map((p) => p.toLowerCase());
}

const cap = (w: string) => w.charAt(0).toUpperCase() + w.slice(1);

export function toCamelCase(words: string[]): string {
  return words[0] + words.slice(1).map(cap).join("");
}

export function toSnakeCase(words: string[]): string {
  return words.join("_");
}

export function toKebabCase(words: string[]): string {
  return words.join("-");
}

// ---------------------------------------------------------------------------
// File paths & e-mail
// ---------------------------------------------------------------------------

/** Return a cleaned Windows path when the selection is one. */
export function detectPath(raw: string): string | null {
  let t = raw.trim();
  if (t.length >= 2 && ((t.startsWith('"') && t.endsWith('"')) || (t.startsWith("'") && t.endsWith("'")))) {
    t = t.slice(1, -1).trim();
  }
  if (!t || t.length > 260 || /[\r\n]/.test(t)) return null;
  if (/^[A-Za-z]:[\\/]/.test(t)) return t;
  if (/^\\\\[^\\\s]+\\[^\\\s]+/.test(t)) return t;
  if (/^%[A-Za-z_][A-Za-z0-9_]*%[\\/]/.test(t)) return t;
  return null;
}

export function detectEmail(raw: string): string | null {
  const t = raw.trim();
  if (!t || t.length > 254 || /\s/.test(t)) return null;
  return /^[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)+$/.test(t) ? t : null;
}
