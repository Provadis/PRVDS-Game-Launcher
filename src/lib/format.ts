import { locale, t } from "./i18n.svelte";

const DAY = 86_400;

export function formatPlaytime(secs: number): string {
  if (secs <= 0) return "–";
  const h = Math.floor(secs / 3600);
  const m = Math.round((secs % 3600) / 60);
  if (h === 0) return t("{m} Min.", { m: Math.max(m, 1) });
  if (h < 10 && m > 0) return t("{h} Std. {m} Min.", { h, m });
  return t("{h} Std.", { h });
}

export function formatDuration(secs: number): string {
  const h = Math.floor(secs / 3600);
  const m = Math.round((secs % 3600) / 60);
  return h > 0 ? t("{h} Std. {m} Min.", { h, m }) : t("{m} Min.", { m: Math.max(m, 1) });
}

export function relativeDay(ts: number | null, now = Date.now() / 1000): string {
  if (!ts) return t("Noch nie");
  const startOfToday = new Date();
  startOfToday.setHours(0, 0, 0, 0);
  const today = startOfToday.getTime() / 1000;
  if (ts >= today) return t("Heute");
  if (ts >= today - DAY) return t("Gestern");
  const days = Math.floor((now - ts) / DAY);
  if (days < 7) return t("vor {n} Tagen", { n: days });
  if (days < 14) return t("vor 1 Woche");
  if (days < 31) return t("vor {n} Wochen", { n: Math.floor(days / 7) });
  if (days < 60) return t("vor 1 Monat");
  if (days < 365) return t("vor {n} Monaten", { n: Math.floor(days / 30) });
  return days < 730 ? t("vor 1 Jahr") : t("vor {n} Jahren", { n: Math.floor(days / 365) });
}

/** "seit 3 Monaten nicht gespielt"; empty for less than two weeks. */
export function notPlayedFor(lastPlayed: number): string {
  const days = Math.floor((Date.now() / 1000 - lastPlayed) / DAY);
  if (days < 14) return "";
  if (days < 31) return t("seit {n} Tagen nicht gespielt", { n: days });
  if (days < 60) return t("seit 1 Monat nicht gespielt");
  if (days < 365) return t("seit {n} Monaten nicht gespielt", { n: Math.floor(days / 30) });
  return days < 730 ? t("seit 1 Jahr nicht gespielt") : t("seit {n} Jahren nicht gespielt", { n: Math.floor(days / 365) });
}

/** One line for a game's tile: "Gestern · 12 Std. gespielt". */
export function playedLine(g: { lastPlayed: number | null; playtimeSecs: number }): string {
  const time = g.playtimeSecs > 0 ? t("{time} gespielt", { time: formatPlaytime(g.playtimeSecs) }) : "";
  if (!g.lastPlayed) return time || t("Noch nie gespielt");
  const long = Date.now() / 1000 - g.lastPlayed > 60 * DAY ? notPlayedFor(g.lastPlayed) : "";
  if (long) return long.charAt(0).toUpperCase() + long.slice(1);
  return [relativeDay(g.lastPlayed), time].filter(Boolean).join(" · ");
}

/** Date and time, e.g. "23. Dez. 2026, 18:30". */
export function formatDateTime(ts: number): string {
  return new Date(ts * 1000).toLocaleString(locale(), { dateStyle: "medium", timeStyle: "short" });
}

/** Size with the unit that fits, counted like Windows does (1024). */
export function formatBytes(bytes: number): string {
  const units = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  while (bytes >= 1024 && i < units.length - 1) {
    bytes /= 1024;
    i++;
  }
  const digits = i === 0 || bytes >= 100 ? 0 : 1;
  return `${bytes.toLocaleString(locale(), { maximumFractionDigits: digits })} ${units[i]}`;
}

/** Space a game takes, or that it is not known. */
export function formatSize(g: { sizeBytes: number | null }): string {
  return g.sizeBytes === null ? t("Unbekannt") : formatBytes(g.sizeBytes);
}

export function formatDate(ts: number): string {
  return new Date(ts * 1000).toLocaleDateString(locale(), { day: "numeric", month: "short", year: "numeric" });
}

export function formatSessionRange(start: number, end: number): string {
  const s = new Date(start * 1000);
  const e = new Date(end * 1000);
  const day = relativeDay(start);
  const dayLabel =
    day === t("Heute") || day === t("Gestern")
      ? day
      : s.toLocaleDateString(locale(), { weekday: "short", day: "numeric", month: "short" });
  const time = (d: Date) => d.toLocaleTimeString(locale(), { hour: "2-digit", minute: "2-digit" });
  return `${dayLabel}, ${time(s)} – ${time(e)}`;
}

/** Deterministic placeholder colours for games without a cover. */
export function placeholderColors(name: string): [string, string] {
  let h = 0;
  for (const c of name) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  const hue = h % 360;
  return [`hsl(${hue} 45% 32%)`, `hsl(${(hue + 20) % 360} 50% 8%)`];
}

/** Playtime per day for the last `days` days (oldest first). */
export function dailyPlaytime(
  sessions: { startedAt: number; endedAt: number }[],
  days = 30,
): { day: Date; secs: number }[] {
  const start = new Date();
  start.setHours(0, 0, 0, 0);
  start.setDate(start.getDate() - (days - 1));
  const buckets = Array.from({ length: days }, (_, i) => {
    const d = new Date(start);
    d.setDate(start.getDate() + i);
    return { day: d, secs: 0 };
  });
  for (const s of sessions) {
    // Split sessions across midnight.
    let from = s.startedAt;
    while (from < s.endedAt) {
      const d = new Date(from * 1000);
      d.setHours(24, 0, 0, 0);
      const to = Math.min(s.endedAt, d.getTime() / 1000);
      const idx = Math.floor((from * 1000 - start.getTime()) / (DAY * 1000));
      if (idx >= 0 && idx < days) buckets[idx].secs += to - from;
      from = to;
    }
  }
  return buckets;
}
