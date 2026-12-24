// Every text the user can see has an English translation: those in the
// interface (`t("…")`, labels) and the messages of the backend (`msg!("…")`).
import { expect, test } from "vitest";
import { en } from "#lib/i18n-en.ts";

const read = (files: Record<string, unknown>) => Object.entries(files) as [string, string][];
const ui = read(import.meta.glob(["/src/**/*.{ts,svelte}", "!/src/lib/i18n*.ts"], { query: "?raw", import: "default", eager: true }));
const rust = read(import.meta.glob(["/crates/*/src/**/*.rs", "/src-tauri/src/**/*.rs"], { query: "?raw", import: "default", eager: true }));

const TEXT = /"(?:[^"\\]|\\.)*"/y;
const value = (literal: string): string => JSON.parse(literal);

/** The texts that the first argument of a call can be: one, or those of `a ? "…" : "…"`. */
function firstArgument(source: string, at: number): string[] {
  const found: string[] = [];
  let depth = 0;
  let before = "(";
  for (let i = at; i < source.length; i++) {
    TEXT.lastIndex = i;
    const text = TEXT.exec(source)?.[0];
    if (text) {
      if ("(?:".includes(before)) found.push(value(text));
      i += text.length - 1;
      before = '"';
      continue;
    }
    const c = source[i];
    if (depth === 0 && (c === "," || c === ")")) break;
    if ("([{".includes(c)) depth++;
    if (")]}".includes(c)) depth--;
    if (c.trim()) before = c;
  }
  return found;
}

/** Without the tests at the end of a file. */
const code = (source: string) => source.split(/#\[cfg\(test\)\]\s*mod \w+ \{/)[0];
const inUi = ui.flatMap(([, source]) => [
  ...[...source.matchAll(/(?<![\w.])t\(/g)].flatMap((m) => firstArgument(source, m.index + m[0].length)),
  ...[...source.matchAll(/\blabel: ("(?:[^"\\]|\\.)*")/g)].map((m) => value(m[1])),
]);
const inRust = rust
  .filter(([file]) => !file.endsWith("/tests.rs"))
  .flatMap(([, source]) => [...code(source).matchAll(/\bmsg!\(\s*("(?:[^"\\]|\\.)*")/g)].map((m) => value(m[1])));

/** The rest of a call up to its closing bracket. */
function call(source: string, at: number): string {
  let depth = 1;
  for (let i = at; i < source.length; i++) {
    TEXT.lastIndex = i;
    const text = TEXT.exec(source)?.[0];
    if (text) i += text.length - 1;
    else if (source[i] === "(") depth++;
    else if (source[i] === ")" && --depth === 0) return source.slice(at, i);
  }
  return source.slice(at);
}

/** Names that are the same in every language. */
const NAMES = ["Steam", "Epic", "Ubisoft", "EA", "Battle.net", "Riot"];

const placeholders = (text: string) => [...text.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();

test("the texts are found at all", () => {
  expect(inUi.length).toBeGreaterThan(400);
  expect(inRust).toContain("Der Name darf nicht leer sein");
  // From a file that includes its tests before this one.
  expect(inRust).toContain("Datenbank beschädigt: {error}");
});

test("every text of the interface is translated", () => {
  expect([...new Set(inUi)].filter((text) => !(text in en) && !NAMES.includes(text))).toEqual([]);
});

test("nothing is shown without being translated", () => {
  const plain = ui.flatMap(([, source]) => source.match(/\bapp\.(error|toast|note)\(\s*["`].*/g) ?? []);
  expect(plain).toEqual([]);
});

test("every message of the backend is translated", () => {
  expect([...new Set(inRust)].filter((text) => !(text in en))).toEqual([]);
});

test("translations have the same values to fill in", () => {
  const wrong = Object.entries(en).filter(([de, text]) => String(placeholders(de)) !== String(placeholders(text)));
  expect(wrong).toEqual([]);
});

test("messages of the backend get all their values", () => {
  const wrong = rust.flatMap(([, source]) =>
    [...code(source).matchAll(/\bmsg!\(\s*("(?:[^"\\]|\\.)*")/g)]
      .map((m) => ({ text: value(m[1]), rest: call(source, m.index + m[0].length) }))
      .filter(({ text, rest }) => String([...rest.matchAll(/(\w+) = /g)].map((a) => a[1]).sort()) !== String(placeholders(text)))
      .map(({ text }) => text),
  );
  expect(wrong).toEqual([]);
});

test("there are no translations of texts that are gone", () => {
  const source = [...ui, ...rust].map(([, s]) => s).join("\n");
  expect(Object.keys(en).filter((text) => !source.includes(JSON.stringify(text)))).toEqual([]);
});
