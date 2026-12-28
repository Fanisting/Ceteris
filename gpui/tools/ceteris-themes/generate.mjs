#!/usr/bin/env node
/**
 * @file gpui/tools/ceteris-themes/generate.mjs
 * @purpose Turn the Electron build's theme sources into the data file the GPUI app embeds
 *   (pebrel_app/src/ceteris_themes/catalog.json), plus test fixtures for the Rust ports of the
 *   Legado live palette and the custom CSS theme parser.
 *
 * Usage (Node 24 or newer, no packages needed for the catalog):
 *   node gpui/tools/ceteris-themes/generate.mjs [--root <repo root>] [--mcu <node_modules dir>]
 *
 *   --root  Ceteris repo root holding src/renderer and src/shared. Default: three levels up.
 *   --mcu   node_modules folder that has @material/material-color-utilities 0.4.0 (for example
 *           an Electron checkout after `npm ci`). Only then are fixtures/legado_live.json
 *           written; without it the existing fixture is left alone.
 *
 * Where the colours come from:
 * - Theme list, labels, groups: ThemePicker.tsx (SINGLE_THEMES, PEARL, BEAMER, LEGADO, PILI).
 * - Interface colours: the theme CSS files in index.tsx import order. A small cascade
 *   evaluator applies every `:root` and `[data-theme='<id>']` rule in source order, then
 *   resolves var() and color-mix(in srgb, ...) to hex, as Chromium computes them on <html>.
 * - Terminal colours: XTERM_THEMES in TerminalView.tsx plus the shared palette modules. Keys a
 *   theme leaves out get xterm.js 6 defaults, so the data is what xterm actually painted.
 * - Chinese names: Legado and Pili `note`, Meizi note, Pearl CSS block comments.
 *
 * GPUI only (user decision 2026-12-06), applied after the Electron sources are read, so the
 * Electron app keeps its own list: the themes in GPUI_DROPPED and the whole Pearl series are
 * left out, and Ceteris Light takes Pili Lime's colours (Pili Lime itself is then left out,
 * so the colours are listed once). Hidden Sea's chosen and button fill is gold, not blue.
 * See "GPUI choices" below.
 *
 * Do not hand edit the output. Change the Electron source (or the GPUI choices) and run this
 * again.
 */
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
function arg(name) {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : undefined;
}
const root = resolve(arg('--root') ?? join(here, '..', '..', '..'));
const mcuDir = arg('--mcu');
const outDir = resolve(here, '..', '..', 'pebrel_app', 'src', 'ceteris_themes');

const read = (rel) => readFileSync(join(root, rel), 'utf8');
const shared = async (name) => import(pathToFileURL(join(root, 'src', 'shared', `${name}.ts`)).href);

const { BEAMER_THEMES } = await shared('beamer-themes');
const { MEIZI_TERMINAL } = await shared('meizi-theme');
const { LEGADO_THEMES } = await shared('legado-themes');
const { PILI_THEMES } = await shared('pili-themes');
const { UI_TOKENS, parseCustomTheme, buildThemeTemplate, CETERIS_DARK_TEMPLATE } =
  await shared('custom-themes');
const { LEGADO_DEFAULT_SEED, LEGADO_PALETTE_STYLES, LEGADO_CONTRAST_LEVELS } =
  await shared('legado-dynamic-ids');
const { legadoLook, LEGADO_ROLES } = await shared('legado-palette');

// ── Source scanning ──────────────────────────────────────────────────────

/** Index of the bracket that closes the one at `start`, skipping strings and comments. */
function matchClose(src, start) {
  const open = src[start];
  const close = { '{': '}', '[': ']', '(': ')' }[open];
  if (!close) throw new Error(`matchClose: no bracket at ${start} (found ${open})`);
  let depth = 0;
  for (let i = start; i < src.length; i++) {
    const c = src[i];
    if (c === '"' || c === "'" || c === '`') {
      for (i++; i < src.length && src[i] !== c; i++) if (src[i] === '\\') i++;
      continue;
    }
    if (c === '/' && src[i + 1] === '/') {
      i = src.indexOf('\n', i);
      if (i < 0) break;
      continue;
    }
    if (c === '/' && src[i + 1] === '*') {
      i = src.indexOf('*/', i) + 1;
      continue;
    }
    if (c === '{' || c === '[' || c === '(') depth++;
    if (c === '}' || c === ']' || c === ')') {
      depth--;
      if (depth === 0) {
        if (c !== close) throw new Error(`matchClose: ${open} at ${start} closed by ${c}`);
        return i;
      }
    }
  }
  throw new Error(`matchClose: ${open} at ${start} is never closed`);
}

/** The object or array literal assigned by `const <name>... =`, as source text. */
function literal(src, name) {
  const m = new RegExp(`const ${name}\\b[^=]*=\\s*`).exec(src);
  if (!m) throw new Error(`literal: const ${name} not found; did the Electron source move?`);
  const start = m.index + m[0].length;
  return src.slice(start, matchClose(src, start) + 1);
}

// The literals only use these names; evaluating them keeps labels and order exact.
const LIGHT = Symbol('LIGHT_EXTENDED_ANSI');
const scope = {
  BEAMER_THEMES,
  LEGADO_THEMES,
  PILI_THEMES,
  MEIZI_TERMINAL,
  LIGHT_EXTENDED_ANSI: LIGHT,
  buildBeamerXtermThemes: () =>
    Object.fromEntries(
      BEAMER_THEMES.map((t) => [
        t.id,
        t.tone === '浅色' ? { ...t.terminal, extendedAnsi: LIGHT } : t.terminal,
      ]),
    ),
  buildLegadoXtermThemes: () =>
    Object.fromEntries(
      LEGADO_THEMES.map((t) => [t.id, t.dark ? t.terminal : { ...t.terminal, extendedAnsi: LIGHT }]),
    ),
  buildPiliXtermThemes: () =>
    Object.fromEntries(
      PILI_THEMES.map((t) => [t.id, t.dark ? t.terminal : { ...t.terminal, extendedAnsi: LIGHT }]),
    ),
};
function evaluate(text) {
  const names = Object.keys(scope);
  return new Function(...names, `return (${text});`)(...names.map((n) => scope[n]));
}

const picker = read('src/renderer/components/ThemePicker.tsx');
const terminalView = read('src/renderer/components/TerminalView.tsx');
const singles = evaluate(literal(picker, 'SINGLE_THEMES'));
const families = ['PEARL', 'BEAMER', 'LEGADO', 'PILI'].map((n) => evaluate(literal(picker, n)));
const xterm = evaluate(literal(terminalView, 'XTERM_THEMES'));

// ── CSS cascade ──────────────────────────────────────────────────────────

const CSS_FILES = [
  'global.css',
  'material.css',
  'pearl-themes.css',
  'beamer-themes.css',
  'meizi-theme.css',
  'legado-themes.css',
  'pili-themes.css',
];
{
  // Guard the hard coded order against index.tsx, the real authority.
  const index = read('src/renderer/index.tsx');
  const order = CSS_FILES.map((f) => index.indexOf(`./styles/${f}'`));
  if (order.some((p) => p < 0) || order.some((p, i) => i > 0 && p < order[i - 1])) {
    throw new Error(`CSS import order in src/renderer/index.tsx no longer matches ${CSS_FILES}`);
  }
}

/** Top level rules of a stylesheet: { selectors: string[], decls: [name, value][] }. */
function parseRules(css) {
  const text = css.replace(/\/\*[\s\S]*?\*\//g, '');
  const rules = [];
  let i = 0;
  while (i < text.length) {
    const brace = text.indexOf('{', i);
    if (brace < 0) break;
    const prelude = text.slice(i, brace).trim();
    const end = matchClose(text, brace);
    if (!prelude.startsWith('@')) {
      rules.push({ selectors: splitTop(prelude, ','), decls: declarations(text.slice(brace + 1, end)) });
    }
    i = end + 1;
  }
  return rules;
}

function splitTop(s, sep) {
  const out = [];
  let depth = 0;
  let cur = '';
  for (const c of s) {
    if (c === '(' || c === '[') depth++;
    if (c === ')' || c === ']') depth--;
    if (c === sep && depth === 0) {
      out.push(cur.trim());
      cur = '';
    } else cur += c;
  }
  if (cur.trim()) out.push(cur.trim());
  return out;
}

function declarations(body) {
  const out = [];
  let depth = 0;
  let cur = '';
  for (const c of body) {
    if (c === '{' || c === '(') depth++;
    if (c === '}' || c === ')') depth--;
    if (c === ';' && depth === 0) {
      push(cur);
      cur = '';
    } else if (depth === 0 && c === '}') {
      cur = '';
    } else cur += c;
  }
  push(cur);
  return out;
  function push(d) {
    const colon = d.indexOf(':');
    if (colon <= 0 || d.includes('{')) return;
    out.push([d.slice(0, colon).trim(), d.slice(colon + 1).trim().replace(/\s+/g, ' ')]);
  }
}

const normalizeSelector = (s) => s.replace(/\s+/g, ' ').replace(/"/g, "'");
const stylesheet = CSS_FILES.flatMap((f) => parseRules(read(`src/renderer/styles/${f}`)));

/** Final custom property values on <html data-theme=id>, in cascade order. */
function cascade(id) {
  const match = new Set([':root', `[data-theme='${id}']`, `html[data-theme='${id}']`]);
  const decls = new Map();
  for (const rule of stylesheet) {
    if (rule.selectors.some((s) => match.has(normalizeSelector(s)))) {
      for (const [k, v] of rule.decls) decls.set(k, v);
    }
  }
  return decls;
}

// ── CSS colour values ────────────────────────────────────────────────────

const NAMED = { white: [255, 255, 255, 1], black: [0, 0, 0, 1], transparent: [0, 0, 0, 0] };

function parseHex(s) {
  const m = /^#([0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/i.exec(s);
  if (!m) return null;
  let h = m[1];
  if (h.length <= 4) h = [...h].map((c) => c + c).join('');
  const n = (i) => parseInt(h.slice(i, i + 2), 16);
  return [n(0), n(2), n(4), h.length === 8 ? n(6) / 255 : 1];
}

/** Evaluates a CSS colour expression against the theme's declarations. Throws when unknown. */
function color(value, decls, depth = 0) {
  if (depth > 20) throw new Error(`color: var() chain too deep at ${value}`);
  const v = value.trim();
  const hex = parseHex(v);
  if (hex) return hex;
  if (NAMED[v.toLowerCase()]) return NAMED[v.toLowerCase()];
  const fn = /^([a-z-]+)\(([\s\S]*)\)$/i.exec(v);
  if (!fn) throw new Error(`color: cannot read "${v}"`);
  const [, name, inner] = fn;
  if (name === 'var') {
    const [ref, ...rest] = splitTop(inner, ',');
    const target = decls.get(ref.trim());
    if (target !== undefined) return color(target, decls, depth + 1);
    if (rest.length) return color(rest.join(','), decls, depth + 1);
    throw new Error(`color: ${ref} is undefined and has no fallback`);
  }
  if (name === 'rgb' || name === 'rgba') {
    const parts = inner.replace(/[,/]/g, ' ').trim().split(/\s+/);
    const ch = parts.slice(0, 3).map((p) => (p.endsWith('%') ? (parseFloat(p) * 255) / 100 : parseFloat(p)));
    const a = parts[3] === undefined ? 1 : parts[3].endsWith('%') ? parseFloat(parts[3]) / 100 : parseFloat(parts[3]);
    return [...ch, a];
  }
  if (name === 'color-mix') {
    const [space, a, b] = splitTop(inner, ',');
    if (space.trim() !== 'in srgb') throw new Error(`color-mix: only srgb is supported, got ${space}`);
    const part = (p) => {
      const m = /^(.*?)\s+(-?[\d.]+)%$/.exec(p.trim());
      return m ? [m[1], parseFloat(m[2])] : [p.trim(), null];
    };
    let [ca, pa] = part(a);
    let [cb, pb] = part(b);
    if (pa === null && pb === null) [pa, pb] = [50, 50];
    else if (pa === null) pa = 100 - pb;
    else if (pb === null) pb = 100 - pa;
    const x = color(ca, decls, depth + 1);
    const y = color(cb, decls, depth + 1);
    const wa = pa / (pa + pb);
    const wb = pb / (pa + pb);
    // Premultiplied interpolation, as the CSS Color 5 spec and Chromium do.
    const alpha = x[3] * wa + y[3] * wb;
    const ch = [0, 1, 2].map((i) =>
      alpha === 0 ? 0 : (x[i] * x[3] * wa + y[i] * y[3] * wb) / alpha,
    );
    const scale = Math.min(1, (pa + pb) / 100);
    return [...ch, alpha * scale];
  }
  throw new Error(`color: unsupported function ${name}() in "${v}"`);
}

function toHex([r, g, b, a]) {
  const h = (n) => Math.max(0, Math.min(255, Math.round(n))).toString(16).padStart(2, '0');
  return `#${h(r)}${h(g)}${h(b)}${a >= 0.999 ? '' : h(a * 255)}`;
}

// Interface roles the GPUI app reads; the 15 Layer 2 tokens plus the Material roles.
const UI_KEYS = [
  ...UI_TOKENS.map(([t]) => t),
  '--md-primary',
  '--md-on-primary',
  '--md-primary-text',
  '--md-secondary-container',
  '--md-on-secondary-container',
  '--md-surface',
  '--md-surface-container',
  '--md-surface-container-high',
  '--md-surface-container-highest',
  '--md-on-surface',
  '--md-on-surface-variant',
  '--md-outline',
  '--md-outline-variant',
  '--md-error',
  '--md-error-text',
  '--md-on-error',
  '--md-inverse-surface',
  '--md-inverse-on-surface',
];

function uiColors(id) {
  const decls = cascade(id);
  const ui = {};
  for (const key of UI_KEYS) {
    const value = decls.get(key);
    if (value === undefined) throw new Error(`theme ${id}: ${key} is not defined by any rule`);
    ui[key] = toHex(color(value, decls));
  }
  const scheme = (decls.get('color-scheme') ?? 'dark').trim();
  return { ui, dark: scheme !== 'light' };
}

// ── Terminal palettes ────────────────────────────────────────────────────

// xterm.js 6 defaults for keys a theme leaves out (DEFAULT_ANSI_COLORS, ThemeService).
const XTERM_DEFAULTS = {
  background: '#000000',
  foreground: '#ffffff',
  cursor: '#ffffff',
  cursorAccent: '#000000',
  selectionBackground: '#ffffff4d',
  black: '#2e3436',
  red: '#cc0000',
  green: '#4e9a06',
  yellow: '#c4a000',
  blue: '#3465a4',
  magenta: '#75507b',
  cyan: '#06989a',
  white: '#d3d7cf',
  brightBlack: '#555753',
  brightRed: '#ef2929',
  brightGreen: '#8ae234',
  brightYellow: '#fce94f',
  brightBlue: '#729fcf',
  brightMagenta: '#ad7fa8',
  brightCyan: '#34e2e2',
  brightWhite: '#eeeeec',
};
const ANSI_KEYS = Object.keys(XTERM_DEFAULTS).slice(5);
const defaulted = [];

function terminal(id, theme) {
  if (!theme) throw new Error(`theme ${id} has no entry in XTERM_THEMES`);
  const get = (k) => {
    if (theme[k] !== undefined) return theme[k].toLowerCase();
    defaulted.push(`${id}.${k}`);
    return XTERM_DEFAULTS[k];
  };
  return {
    background: get('background'),
    foreground: get('foreground'),
    cursor: get('cursor'),
    cursor_text: get('cursorAccent'),
    selection: get('selectionBackground'),
    ansi: ANSI_KEYS.map(get),
    // LIGHT_EXTENDED_ANSI: 232..255 grey ramp compressed to stay readable on light paper.
    light_ramp: theme.extendedAnsi === LIGHT,
  };
}

// ── Catalog ──────────────────────────────────────────────────────────────

const pearlZh = new Map(
  [...read('src/renderer/styles/pearl-themes.css').matchAll(/\/\* ([A-Za-z ]+)\(([^)]+)\)/g)].map(
    (m) => [m[1].trim(), m[2].trim()],
  ),
);
const zhNote = (note) => (note && /[一-鿿]/.test(note) ? note : undefined);
const legadoById = new Map(LEGADO_THEMES.map((t) => [t.id, t]));
const piliById = new Map(PILI_THEMES.map((t) => [t.id, t]));
const GROUPS = { PEARL: 'pearl', BEAMER: 'beamer', 'LEGADO MD3': 'legado', PILI: 'pili' };

const themes = [];
function add(option, group, familyLabel) {
  const live = option.id.startsWith('legado-md3-seed')
    ? 'seed'
    : option.id.startsWith('legado-md3-accent')
      ? 'accent'
      : undefined;
  const md3 = legadoById.get(option.id) ?? piliById.get(option.id);
  const entry = {
    id: option.id,
    group,
    label: option.label,
    name: familyLabel ? `${familyLabel} ${option.label}` : option.label,
    name_zh:
      group === 'pearl' ? pearlZh.get(option.label) : zhNote(md3?.note ?? option.note),
    note: option.note && !zhNote(option.note) ? option.note : undefined,
    dark: option.dark,
  };
  if (live) {
    themes.push({ ...entry, live, seed: LEGADO_DEFAULT_SEED });
    return;
  }
  const { ui, dark } = uiColors(option.id);
  if (dark !== option.dark) {
    throw new Error(`theme ${option.id}: ThemePicker says dark=${option.dark}, CSS says ${dark}`);
  }
  themes.push({
    ...entry,
    ui,
    terminal: terminal(option.id, xterm[option.id]),
    ...(md3 ? { md3: md3.scheme } : {}),
    ...(piliById.get(option.id) ? { seed: piliById.get(option.id).seed } : {}),
  });
}
for (const option of singles) add(option, 'ceteris');
for (const family of families) {
  const group = GROUPS[family.label.toUpperCase()];
  if (!group) throw new Error(`unknown theme family ${family.label}`);
  for (const option of family.options) add(option, group, family.label);
}

const ids = new Set(themes.map((t) => t.id));
for (const id of Object.keys(xterm)) {
  if (!ids.has(id)) throw new Error(`XTERM_THEMES has ${id} but the picker never lists it`);
}

// ── GPUI choices ─────────────────────────────────────────────────────────

const M3_LIGHT = {
  bg: '#f3edf7', surface: '#fef7ff', overlay: '#f3edf7', hover: '#ece6f0', active: '#e6e0e9',
  border: '#cac4d0', strong: '#79747e', fg: '#1d1b20', muted: '#49454f', subtle: '#625b71',
  primary: '#6750a4', onPrimary: '#ffffff', tertiary: '#7d5260', selected: '#e8def8',
  onSelected: '#4a4458', link: '#0061a4', selection: '#e8def8', success: '#006c4e',
  warning: '#974800', danger: '#b3261e', info: '#0061a4',
};
const M3_LIGHT_ANSI = [
  '#1d1b20', '#b3261e', '#006c4e', '#974800', '#0061a4', '#6750a4', '#00677d', '#cac4d0',
  '#79747e', '#dc362e', '#1f8a67', '#b5651d', '#2979c9', '#7f67be', '#1c829a', '#e6e0e9',
];
const M3_DARK = {
  bg: '#211f26', surface: '#141218', overlay: '#2b2930', hover: '#2b2930', active: '#36343b',
  border: '#49454f', strong: '#938f99', fg: '#e6e0e9', muted: '#cac4d0', subtle: '#b0a7c0',
  primary: '#d0bcff', onPrimary: '#381e72', tertiary: '#efb8c8', selected: '#4a4458',
  onSelected: '#e8def8', link: '#9ecaff', selection: '#4a4458', success: '#6ddbac',
  warning: '#ffb781', danger: '#f2b8b5', info: '#9ecaff',
};
const M3_DARK_ANSI = [
  '#36343b', '#f2b8b5', '#6ddbac', '#ffb781', '#9ecaff', '#d0bcff', '#7fd6ea', '#cac4d0',
  '#938f99', '#ffdad6', '#89f8c7', '#ffdcc5', '#d1e4ff', '#eaddff', '#b5ecf8', '#f5eff7',
];

const GPUI_DROPPED = new Set([
  'light-pink',
  'fairyfloss',
  'ubuntu',
  'windows-terminal',
  'tokyo-night',
  'tokyo-night-day',
]);
const GPUI_DROPPED_GROUPS = new Set(['pearl']);
/** Ceteris Light shows this theme's colours; the source theme is then dropped. */
const CETERIS_LIGHT_FROM = 'pili-lime';

for (const id of [...GPUI_DROPPED, CETERIS_LIGHT_FROM, 'ceteris-light']) {
  if (!ids.has(id)) throw new Error(`GPUI choices name ${id}, which the picker no longer lists`);
}
const lightSource = themes.find((t) => t.id === CETERIS_LIGHT_FROM);
const ceterisLight = themes.find((t) => t.id === 'ceteris-light');
if (lightSource.dark || ceterisLight.dark) throw new Error('Ceteris Light must take a light theme');
for (const key of ['ui', 'terminal', 'md3', 'seed']) {
  if (lightSource[key] === undefined) delete ceterisLight[key];
  else ceterisLight[key] = lightSource[key];
}
/**
 * Hidden Sea's chosen rows and filled buttons are soft gold instead of Phoebe's light blue
 * (user, 2026-12-25). Pebrel mixes the button fill from this colour too.
 */
const hiddenSea = themes.find((t) => t.id === 'legado-md3-phoebe');
if (!hiddenSea) throw new Error('GPUI choices recolour legado-md3-phoebe, which the picker no longer lists');
hiddenSea.ui['--md-secondary-container'] = '#f0e3a8';
hiddenSea.ui['--md-on-secondary-container'] = '#524700';
// The roles these two tokens come from, so the theme stays consistent with its own scheme.
hiddenSea.md3.secondaryContainer = '#f0e3a8';
hiddenSea.md3.onSecondaryContainer = '#524700';
/**
 * Material Light and Material Dark: the Material 3 baseline scheme as GPUI Material ships it
 * (Apache-2.0, https://github.com/wangdiandao/gpui-material, `theme/src/generated.rs`), user
 * request 2026-12-28. Frame = surface container, page = surface, chosen = secondary container.
 */
function materialThemes() {
  const look = (id, label, dark, c, ansi) => ({
    id,
    group: 'ceteris',
    label,
    name: label,
    dark,
    ui: {
      '--color-bg-primary': c.surface,
      '--color-bg-secondary': c.bg,
      '--color-bg-elevated': c.overlay,
      '--color-bg-hover': c.hover,
      '--color-bg-active': c.active,
      '--color-bg-strong': c.strong,
      '--color-text-primary': c.fg,
      '--color-text-secondary': c.muted,
      '--color-text-muted': c.subtle,
      '--color-danger': c.danger,
      '--color-warning': c.warning,
      '--color-success': c.success,
      '--color-info': c.info,
      '--color-accent-secondary': c.link,
      '--color-accent-special': c.tertiary,
      '--md-primary': c.primary,
      '--md-on-primary': c.onPrimary,
      '--md-primary-text': c.primary,
      '--md-secondary-container': c.selected,
      '--md-on-secondary-container': c.onSelected,
      '--md-surface': c.surface,
      '--md-surface-container': c.bg,
      '--md-surface-container-high': c.overlay,
      '--md-surface-container-highest': c.active,
      '--md-on-surface': c.fg,
      '--md-on-surface-variant': c.muted,
      '--md-outline': c.strong,
      '--md-outline-variant': c.border,
      '--md-error': c.danger,
      '--md-error-text': c.danger,
      '--md-on-error': c.bg,
      '--md-inverse-surface': c.fg,
      '--md-inverse-on-surface': c.bg,
    },
    terminal: {
      background: c.surface,
      foreground: c.fg,
      cursor: c.primary,
      cursor_text: c.surface,
      selection: c.selection,
      ansi,
      light_ramp: !dark,
    },
  });
  return [
    look('material-light', 'Material Light', false, M3_LIGHT, M3_LIGHT_ANSI),
    look('material-dark', 'Material Dark', true, M3_DARK, M3_DARK_ANSI),
  ];
}
const kept = themes.filter(
  (t) => !GPUI_DROPPED.has(t.id) && !GPUI_DROPPED_GROUPS.has(t.group) && t.id !== CETERIS_LIGHT_FROM,
);
themes.length = 0;
themes.push(...materialThemes(), ...kept);

const catalog = {
  format: 'ceteris-themes',
  version: 1,
  source: 'generated by gpui/tools/ceteris-themes/generate.mjs; do not edit',
  default_theme: 'ceteris-dark',
  legado: {
    default_seed: LEGADO_DEFAULT_SEED,
    styles: [...LEGADO_PALETTE_STYLES],
    contrast_levels: LEGADO_CONTRAST_LEVELS,
  },
  // What a user theme file falls back to: every `:root` declaration, as on <html> while a
  // custom theme is selected. Material roles stay as var()/color-mix() so the app derives
  // them from the file's own colours, exactly as Chromium does.
  custom_base: Object.fromEntries(
    [...cascade('custom:\u0000')].filter(([k]) => k.startsWith('--') || k === 'color-scheme'),
  ),
  groups: [
    { id: 'ceteris', name: 'Ceteris' },
    { id: 'beamer', name: 'Beamer' },
    { id: 'legado', name: 'Legado MD3' },
    { id: 'pili', name: 'Pili' },
  ],
  themes,
};
mkdirSync(join(outDir, 'fixtures'), { recursive: true });
writeFileSync(join(outDir, 'catalog.json'), `${JSON.stringify(catalog, null, 1)}\n`);
console.log(`catalog.json: ${themes.length} themes (${themes.filter((t) => t.live).length} live)`);
if (defaulted.length) console.log(`xterm defaults filled: ${defaulted.join(', ')}`);

// ── Fixtures for the Rust ports ──────────────────────────────────────────

// Custom CSS theme parser parity (src/shared/custom-themes.ts parseCustomTheme).
const lightTemplate = buildThemeTemplate({
  ...CETERIS_DARK_TEMPLATE,
  name: 'Paper Mint',
  dark: false,
  tokens: { ...CETERIS_DARK_TEMPLATE.tokens, '--color-bg-primary': '#f7fbf9' },
});
const cssSamples = [
  ['_template.css', buildThemeTemplate(CETERIS_DARK_TEMPLATE)],
  ['My Theme.css', buildThemeTemplate(CETERIS_DARK_TEMPLATE)],
  ['paper-mint.css', lightTemplate],
  [
    'partial.css',
    `/* @name Only Three */\n:root {\n  --color-bg-primary: #fdf6e3;\n  --color-text-primary: #073642;\n  --color-accent-special: var(--brand, #268bd2);\n  --terminal-red: var(--color-accent-special);\n}\n.tab { border-radius: 0; }\n`,
  ],
  ['no-root.css', `.tab { color: red; }\n`],
  ['dark-by-scheme.css', `:root { color-scheme: dark; --color-bg-primary: #fafafa; }\n`],
  ['notes.txt', `:root { --color-bg-primary: #000; }`],
  ['中文.css', `:root { --color-bg-primary: #000; }`],
];
const customFixtures = cssSamples.map(([file, text]) => {
  const parsed = parseCustomTheme(file, text);
  return {
    file,
    text,
    expected: parsed && {
      id: parsed.id,
      name: parsed.name,
      dark: parsed.dark,
      terminal: parsed.terminal,
      warnings: parsed.warnings.length,
    },
  };
});
writeFileSync(join(outDir, 'fixtures', 'custom_css.json'), `${JSON.stringify(customFixtures, null, 1)}\n`);
console.log(`fixtures/custom_css.json: ${customFixtures.length} samples`);

// Live Legado parity: material-color-utilities scheme + legadoLook, as legado-dynamic.ts does.
if (mcuDir) {
  // The package ships extensionless relative imports meant for bundlers; Node needs ".js".
  const { registerHooks } = await import('node:module');
  registerHooks({
    resolve(specifier, context, next) {
      try {
        return next(specifier, context);
      } catch (error) {
        if (error.code !== 'ERR_MODULE_NOT_FOUND' || !specifier.startsWith('.')) throw error;
        return next(`${specifier}.js`, context);
      }
    },
  });
  const mcu = await import(
    pathToFileURL(join(resolve(mcuDir), '@material', 'material-color-utilities', 'index.js')).href
  );
  const classes = {
    tonalSpot: mcu.SchemeTonalSpot,
    neutral: mcu.SchemeNeutral,
    vibrant: mcu.SchemeVibrant,
    expressive: mcu.SchemeExpressive,
    rainbow: mcu.SchemeRainbow,
    fruitSalad: mcu.SchemeFruitSalad,
    monochrome: mcu.SchemeMonochrome,
    fidelity: mcu.SchemeFidelity,
    content: mcu.SchemeContent,
  };
  const cases = [];
  for (const seed of [LEGADO_DEFAULT_SEED, '#e91e63', '#5cb67b']) {
    for (const style of LEGADO_PALETTE_STYLES) {
      for (const contrast of Object.keys(LEGADO_CONTRAST_LEVELS)) {
        for (const dark of [false, true]) {
          const scheme = new classes[style](
            mcu.Hct.fromInt(mcu.argbFromHex(seed)),
            dark,
            LEGADO_CONTRAST_LEVELS[contrast],
          );
          const md3 = {};
          for (const role of LEGADO_ROLES) {
            md3[role] = mcu.hexFromArgb(mcu.MaterialDynamicColors[role].getArgb(scheme)).toLowerCase();
          }
          const look = legadoLook(md3, dark);
          cases.push({ seed, style, contrast, dark, md3, tokens: look.tokens, terminal: look.terminal });
        }
      }
    }
  }
  writeFileSync(join(outDir, 'fixtures', 'legado_live.json'), `${JSON.stringify(cases)}\n`);
  console.log(`fixtures/legado_live.json: ${cases.length} cases`);
}
