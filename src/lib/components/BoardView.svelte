<script lang="ts">
  import { t } from "#lib/i18n.svelte.ts";
  import { onDestroy, untrack } from "svelte";
  import { prefersReducedMotion } from "svelte/motion";
  import { fade } from "svelte/transition";
  import { api } from "#lib/api.ts";
  import { app } from "#lib/state.svelte.ts";
  import { MAX_FIELD_COLS, MAX_FIELD_ROWS, STATUSES, bandFormat, sizesFor, statusLabel, type Board, type BoardField, type BoardSlot, type Flow, type Format, type Game, type TileSize } from "#lib/types.ts";
  import { formatPlaytime, playedLine } from "#lib/format.ts";
  import { auraOf, boardAuraOn, fieldWash, rgba, vivid } from "#lib/aura.ts";
  import { UndoSteps } from "#lib/undo.svelte.ts";
  import { area, dropSpot, gamesOf, group, release, resizeIn, replaceAt, span, swapInto, type Spot } from "#lib/tiles.ts";
  import { ARRANGE, arrange, guides, snapMove, type Arrange, type Line } from "#lib/align.ts";
  import Band from "./Band.svelte";
  import BackgroundPicker from "./BackgroundPicker.svelte";
  import BoardBackdrop from "./BoardBackdrop.svelte";
  import GameBackdrop from "./GameBackdrop.svelte";
  import Cover from "./Cover.svelte";
  import FieldStylePicker from "./FieldStylePicker.svelte";
  import Switcher from "./Switcher.svelte";
  import SwitcherGames from "./SwitcherGames.svelte";
  import Tilt from "./Tilt.svelte";
  import Icon from "./Icon.svelte";

  let { id }: { id: number } = $props();

  // Geometry (px). Fields sit on a 24 px grid, covers are 2:3.
  const STEP = 24;
  const CW = 132;
  const CH = 198;
  const GAP = 14;
  const PAD = 16;
  const HEAD = 46;
  // Sizes are rounded up to whole grid steps, so field edges line up with
  // each other; the covers sit centred in the extra space.
  const toStep = (px: number) => Math.ceil(px / STEP) * STEP;
  const colsW = (cols: number) => toStep(cols * CW + (cols - 1) * GAP + 2 * PAD);
  /** Room for the scrollbar of a field that scrolls sideways. */
  const SCROLLBAR = 12;

  // A field is at most as wide as the window; anything wider scrolls
  // sideways inside the field.
  let mainW = $state(0);
  const MAIN_PAD = 48;
  function maxW(left: number) {
    const avail = Math.floor((mainW - 2 * MAIN_PAD - left) / STEP) * STEP;
    return Math.max(colsW(1), avail);
  }
  const left = (f: BoardField) => f.x * STEP + (f.dx ?? 0);
  const top = (f: BoardField) => f.y * STEP + (f.dy ?? 0);
  /** A place in px as a field stores it. */
  const place = (l: number, t: number) => ({ x: Math.floor(l / STEP), dx: l % STEP, y: Math.floor(t / STEP), dy: t % STEP });
  /** Shown width of a field where it is. */
  const fieldW = (f: BoardField) => Math.min(colsW(f.cols), mainW ? maxW(left(f)) : Infinity);
  /** Whether the field's games are wider than the field. */
  const scrolls = (f: BoardField) => colsW(gridCols(f)) > fieldW(f);
  /** Height of its rows with covers in their own shape. */
  const coversH = (f: BoardField) => f.rows * CH + (f.rows - 1) * GAP;
  /** The least room below the covers. */
  const minFoot = (f: BoardField) => 2 * PAD + (scrolls(f) ? SCROLLBAR : 0);
  const naturalH = (f: BoardField) => toStep(HEAD + coversH(f) + minFoot(f));
  const fieldH = (f: BoardField) => Math.max(naturalH(f), f.height ?? 0);
  const bottom = (f: BoardField) => top(f) + fieldH(f);
  const stretched = (f: BoardField) => fieldH(f) > naturalH(f);
  /** Height of a slot. A field pulled to the edge of another one shares its
   * extra height among its rows, so that the covers end level as well. */
  function slotH(f: BoardField) {
    if (!stretched(f)) return CH;
    const mate = shown?.fields.find((o) => o.id !== f.id && !stretched(o) && bottom(o) === bottom(f));
    const foot = Math.max(minFoot(f), mate ? naturalH(mate) - HEAD - coversH(mate) : 0);
    return Math.max(CH, (fieldH(f) - HEAD - foot - (f.rows - 1) * GAP) / f.rows);
  }

  // ---- fields that fill themselves ----------------------------------------------

  /** Shows the games of a collection or with a status instead of placed ones. */
  const auto = (f: BoardField) => f.collectionId != null || f.status != null;

  function autoGames(f: BoardField): Game[] {
    const cid = f.collectionId;
    return app.games
      .filter((g) => !g.hidden && (cid != null ? g.collections.includes(cid) : g.status === f.status))
      .sort((a, b) => a.name.localeCompare(b.name));
  }
  /** Columns of the slot grid: such a field grows sideways to fit all its games. */
  function gridCols(f: BoardField) {
    if (!auto(f)) return f.cols;
    return Math.max(f.cols, Math.ceil(autoGames(f).length / f.rows));
  }
  /** With more than one game it is a switcher. */
  type Tile = { col: number; row: number; size: TileSize; cols?: number; rows?: number; games: Game[]; flow?: Flow };
  /** Every tile in a field with its place. */
  function placed(f: BoardField): Tile[] {
    if (auto(f)) {
      const cols = gridCols(f);
      return autoGames(f).map((game, i) => ({ col: i % cols, row: Math.floor(i / cols), size: "normal", games: [game] }));
    }
    return f.slots.flatMap((s) => {
      const games = gamesOf(s).flatMap((id) => app.byId.get(id) ?? []);
      return games.length ? [{ col: s.col, row: s.row, size: s.size ?? "normal", cols: s.cols, rows: s.rows, games, flow: s.flow }] : [];
    });
  }
  const gameCount = (f: BoardField) => placed(f).reduce((n, p) => n + p.games.length, 0);
  /** What the slot grid shows, row by row: tiles and the free slots between. */
  function cells(f: BoardField): Tile[] {
    const out = placed(f);
    const taken = new Set(out.flatMap((p) => area(p).map(String)));
    const cols = gridCols(f);
    for (let row = 0; row < f.rows; row++)
      for (let col = 0; col < cols; col++) if (!taken.has(String([col, row]))) out.push({ col, row, size: "normal", games: [] });
    return out.sort((a, b) => a.row - b.row || a.col - b.col);
  }
  /** What a field that fills itself shows, for the edit mode. */
  function autoLabel(f: BoardField) {
    if (f.collectionId == null) return t("Status: {name}", { name: statusLabel(f.status ?? "none") });
    const name = app.collections.find((c) => c.id === f.collectionId)?.name;
    return name ? t("Sammlung: {name}", { name }) : t("Sammlung (gelöscht)");
  }

  let board = $derived(app.boards.find((b) => b.id === id) ?? null);
  let draft = $state<Board | null>(null);
  let shown = $derived(draft ?? board);
  let editing = $derived(draft !== null);
  let saving = $state(false);
  let search = $state("");
  let pickingBg = $state(false);
  /** The field whose style is being picked. */
  let styling = $state<string | null>(null);

  // Cover colours that tint the fields ("aura"), keyed by game and cover.
  const auraOn = boardAuraOn();
  let auras = $state<Record<string, [number, number, number]>>({});
  const auraKey = (g: Game) => `${g.id}:${g.coverPath ?? ""}`;
  $effect(() => {
    if (!shown) return;
    for (const f of shown.fields) {
      if (!auraOn && f.style !== "border") continue;
      for (const g of placed(f).flatMap((p) => p.games)) {
        const k = auraKey(g);
        if (untrack(() => auras[k])) continue;
        auraOf(g).then((rgb) => (auras[k] = rgb));
      }
    }
  });
  function auraFor(g: Game) {
    return auraOn ? auras[auraKey(g)] : undefined;
  }
  /** The colours of the covers in view, by column. */
  function coloursOf(f: BoardField) {
    // Only what is in view at first counts, so a long collection does not
    // turn into a grey average.
    return placed(f).flatMap(({ games, ...at }) => {
      // A switcher counts with its first game, so the field keeps its colours.
      const rgb = at.col < f.cols ? auras[auraKey(games[0])] : undefined;
      return rgb ? [{ col: at.col + (span(at).cols - 1) / 2, rgb }] : [];
    });
  }
  const washOf = (f: BoardField) => (auraOn && f.style !== "bare" ? fieldWash(f.cols, coloursOf(f)) : null);
  function borderOf(f: BoardField) {
    if (f.style !== "border") return null;
    if (f.borderColor) return `linear-gradient(${f.borderColor}, ${f.borderColor})`;
    return fieldWash(f.cols, coloursOf(f).map((c) => ({ ...c, rgb: vivid(c.rgb) })), 1);
  }
  /** The field being moved or resized, and whether it sits on another one. */
  let dragging = $state<{ id: string; mode: "move" | "resize" | "band"; blocked: boolean } | null>(null);
  /** What the dragged field is level with. */
  let lines = $derived.by((): Line[] => {
    const f = draft?.fields.find((f) => f.id === dragging?.id);
    if (!draft || !f || !dragging || dragging.blocked || dragging.mode === "band") return [];
    if (dragging.mode === "move") return guides(rect(f), draft.fields.filter((o) => o !== f).map((o) => rect(o)));
    const row = draft.fields.filter((o) => bottom(o) === bottom(f)).map((o) => rect(o));
    if (row.length < 2 || !stretched(f)) return [];
    const l = Math.min(...row.map((r) => r.l));
    return [{ l, t: bottom(f), w: Math.max(...row.map((r) => r.r)) - l, h: 0 }];
  });

  let filled = $derived(shown ? shown.fields.reduce((n, f) => n + placed(f).length, 0) : 0);
  let canvasW = $derived(
    shown ? Math.max(0, ...shown.fields.map((f) => left(f) + fieldW(f))) + (editing ? 240 : 0) : 0,
  );
  let canvasH = $derived(
    shown ? Math.max(0, ...shown.fields.map(bottom)) + (editing ? 320 : 0) : 0,
  );
  let pool = $derived(
    app.games
      .filter((g) => !g.hidden && g.name.toLowerCase().includes(search.trim().toLowerCase()))
      .sort((a, b) => a.name.localeCompare(b.name)),
  );

  function startEdit() {
    if (!board) return;
    draft = structuredClone($state.snapshot(board));
    steps.reset($state.snapshot(draft));
  }

  const steps = new UndoSteps();
  $effect(() => {
    // A drag counts once it is over.
    if (!draft || dragging) return;
    const now = $state.snapshot(draft);
    untrack(() => steps.record(now));
  });

  function undo() {
    const before = dragging ? null : steps.undo();
    if (!before) return;
    draft = structuredClone(before);
    if (!draft.fields.some((f) => f.id === styling)) styling = null;
    unpick();
  }

  function endEdit() {
    draft = null;
    styling = null;
    pickingBg = false;
    steps.reset(null);
    unpick();
  }

  function onKey(e: KeyboardEvent) {
    if (!editing) return;
    if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "z") {
      // Text fields undo their own typing.
      const el = e.target as HTMLElement;
      if (el.matches("textarea, input:not([type=range], [type=checkbox], [type=radio], [type=color])")) return;
      e.preventDefault();
      undo();
    }
    if (e.key !== "Escape") return;
    if (picked || marked.length) unpick();
    else endEdit();
  }

  async function save() {
    if (!draft) return;
    saving = true;
    try {
      const saved = await api.saveBoard($state.snapshot(draft));
      app.boards = app.boards.map((b) => (b.id === saved.id ? saved : b));
      endEdit();
    } catch (e) {
      app.error(e);
    } finally {
      saving = false;
    }
  }

  const playtimeOf = (g: Game) =>
    g.playtimeSecs > 0 ? t("{time} gespielt", { time: formatPlaytime(g.playtimeSecs) }) : g.lastPlayed ? "" : t("Noch nie gespielt");

  // ---- fields --------------------------------------------------------------

  function rect(f: BoardField, cols = f.cols, rows = f.rows) {
    const g = { ...f, cols, rows };
    return { l: left(g), t: top(g), r: left(g) + fieldW(g), b: bottom(g) };
  }

  /** The fields that `f` would touch in this place and size. */
  function touching(f: BoardField, cols = f.cols, rows = f.rows, among = draft?.fields ?? []) {
    const a = rect(f, cols, rows);
    return among.filter((o) => {
      if (o.id === f.id) return false;
      const b = rect(o);
      // Keep at least one grid step between fields.
      return a.l < b.r + STEP && b.l < a.r + STEP && a.t < b.b + STEP && b.t < a.b + STEP;
    });
  }

  /** Moves the fields that a grown field touches down below it. */
  function makeRoom(f: BoardField) {
    for (const o of touching(f)) {
      o.y = Math.ceil(rect(f).b / STEP) + 1;
      o.dy = 0;
      makeRoom(o);
    }
  }

  /** `source`: what fills the field, "c" and a collection's id or "s" and a status. */
  function addField(source = "") {
    if (!draft) return;
    const ids = new Set(draft.fields.map((f) => f.id));
    let n = draft.fields.length;
    while (ids.has(`f${n}`)) n++;
    const bottom = Math.max(0, ...draft.fields.map((f) => Math.ceil(rect(f).b / STEP) + 1));
    const collection = source.startsWith("c") ? app.collections.find((c) => c.id === Number(source.slice(1))) : undefined;
    const status = STATUSES.find((s) => source === `s${s.id}`);
    const title = collection?.name ?? (status ? t(status.label) : t("Neues Feld"));
    const field: BoardField = { id: `f${n}`, title, x: 0, y: bottom, cols: 4, rows: 1, slots: [], collectionId: collection?.id ?? null, status: status?.id ?? null };
    if (auto(field)) field.cols = Math.min(Math.max(1, autoGames(field).length), 8);
    draft.fields.push(field);
  }

  /** Turns vertical wheel turns into sideways scrolling over a field that
   * scrolls, until its end is reached; then the page scrolls on. */
  function sideScroll(el: HTMLElement) {
    const onWheel = (e: WheelEvent) => {
      if (el.scrollWidth <= el.clientWidth || Math.abs(e.deltaY) <= Math.abs(e.deltaX)) return;
      const max = el.scrollWidth - el.clientWidth;
      if ((e.deltaY < 0 && el.scrollLeft <= 0) || (e.deltaY > 0 && el.scrollLeft >= max - 1)) return;
      e.preventDefault();
      el.scrollLeft += e.deltaY;
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return { destroy: () => el.removeEventListener("wheel", onWheel) };
  }

  function removeField(f: BoardField) {
    if (!draft) return;
    if (!auto(f) && f.slots.length && !confirm(t("Feld „{name}“ mit {n} Spielen entfernen?", { name: f.title || t("ohne Titel"), n: gameCount(f) }))) return;
    draft.fields = draft.fields.filter((x) => x.id !== f.id);
    unpick();
  }

  type Height = { rows: number; height: number | null };

  /** The height nearest to `wanted` px: that of whole rows, or one that ends
   * level with a field beside it. `now` stays possible in any case. */
  function snapHeight(f: BoardField, wanted: number, minRows: number, now: Height): Height {
    const px = (h: Height) => fieldH({ ...f, ...h });
    const whole: Height[] = [];
    for (let rows = minRows; rows <= MAX_FIELD_ROWS; rows++) whole.push({ rows, height: null });
    const own = rect(f);
    const edges = (draft?.fields ?? []).flatMap((o): Height[] => {
      const r = rect(o);
      if (o.id === f.id || (r.l < own.r && own.l < r.r)) return [];
      const height = r.b - top(f);
      const under = whole.findLast((h) => px(h) < height);
      // Covers get at most half as high again.
      if (!under || (height - px(under)) / under.rows > CH / 2) return [];
      return [{ rows: under.rows, height }];
    });
    const off = (h: Height) => Math.abs(px(h) - wanted);
    return [now, ...whole, ...edges].reduce((a, b) => (off(b) < off(a) ? b : a));
  }

  // ---- several fields at once --------------------------------------------------

  /** The fields marked for aligning. */
  let marked = $state<string[]>([]);
  let markedFields = $derived(draft?.fields.filter((f) => marked.includes(f.id)) ?? []);
  /** Whether the last press on a handle was a drag, not a click. */
  let wasDrag = false;

  function mark(f: BoardField) {
    if (wasDrag) {
      wasDrag = false;
      return;
    }
    const next = marked.includes(f.id) ? marked.filter((id) => id !== f.id) : [...marked, f.id];
    unpick();
    marked = next;
  }

  /** The marked fields in their new places; null if nothing would change or
   * fields would touch. */
  function arranged(how: Arrange): BoardField[] | null {
    if (!draft || markedFields.length < (how.startsWith("spread") ? 3 : 2)) return null;
    const to = arrange(markedFields.map((f) => rect(f)), how);
    const moved = markedFields.map((f, i) => ({ ...f, ...place(to[i].l, to[i].t) }));
    if (moved.every((f, i) => left(f) === left(markedFields[i]) && top(f) === top(markedFields[i]))) return null;
    const all = draft.fields.map((f) => moved.find((m) => m.id === f.id) ?? f);
    return moved.some((f) => touching(f, f.cols, f.rows, all).length) ? null : moved;
  }

  function align(how: Arrange) {
    for (const { id, x, dx, y, dy } of arranged(how) ?? []) Object.assign(draft?.fields.find((f) => f.id === id) ?? {}, { x, dx, y, dy });
  }

  /** Drag a field by its handle (move) or its corner (resize), snapping to
   * other fields and the grid. It may pass over other fields; it glows red while it would
   * overlap one, and snaps back if let go there. */
  function startDrag(e: PointerEvent, f: BoardField, mode: "move" | "resize") {
    if (!draft || e.button !== 0) return;
    e.preventDefault();
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    const start = { px: e.clientX, py: e.clientY, at: rect(f), cols: f.cols, rows: f.rows, height: f.height ?? null };
    // Shrinking never cuts off a placed game.
    const minCols = Math.max(1, ...f.slots.map((s) => s.col + span(s).cols));
    const minRows = Math.max(1, ...f.slots.map((s) => s.row + span(s).rows));
    wasDrag = false;
    dragging = { id: f.id, mode, blocked: false };
    const move = (ev: PointerEvent) => {
      const dx = ev.clientX - start.px;
      const dy = ev.clientY - start.py;
      if (mode === "move") {
        // A click does not move it.
        if (!wasDrag && Math.hypot(dx, dy) < 4) return;
        wasDrag = true;
        const { l, t, r, b } = start.at;
        const others = (draft?.fields ?? []).filter((o) => o.id !== f.id).map((o) => rect(o));
        const to = snapMove({ l: l + dx, t: t + dy, r: r + dx, b: b + dy }, others, STEP);
        Object.assign(f, place(to.l, to.t));
      } else {
        f.cols = Math.min(MAX_FIELD_COLS, Math.max(minCols, start.cols + Math.round(dx / (CW + GAP))));
        Object.assign(f, snapHeight(f, start.at.b - start.at.t + dy, minRows, { rows: start.rows, height: start.height }));
      }
      dragging = { id: f.id, mode, blocked: touching(f).length > 0 };
    };
    const up = () => {
      if (dragging?.blocked) {
        Object.assign(f, place(start.at.l, start.at.t));
        f.cols = start.cols;
        f.rows = start.rows;
        f.height = start.height;
      }
      dragging = null;
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
      el.removeEventListener("pointercancel", up);
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", up);
  }

  // ---- slots ---------------------------------------------------------------

  const SLOT_MIME = "application/x-board-slot";
  const GAME_MIME = "application/x-game-id";

  /** The game being dragged; its data can't be read before the drop. */
  let dragged: { gameId: number; from: { field: string; col: number; row: number } | null } | null = null;
  /** Where it would land. */
  let landing = $state<({ field: string } & Spot) | null>(null);

  function dragGame(e: DragEvent, gameId: number, from: typeof landing = null) {
    dragged = { gameId, from: from && { field: from.field, col: from.col, row: from.row } };
    e.dataTransfer?.setData(GAME_MIME, String(gameId));
    if (from) e.dataTransfer?.setData(SLOT_MIME, "1");
    if (e.dataTransfer) e.dataTransfer.effectAllowed = "copyMove";
  }

  function dragEnd() {
    dragged = null;
    landing = null;
  }

  const slotAt = (f: BoardField, at: { col: number; row: number }) => f.slots.find((s) => s.col === at.col && s.row === at.row);

  /** What dropping the dragged game on a slot does: where it lands and the
   * fields' slots after that. Null if there is no room for it. */
  function planDrop(f: BoardField, col: number, row: number) {
    if (!draft || !dragged || auto(f)) return null;
    const { gameId, from } = dragged;
    const srcField = from && draft.fields.find((x) => x.id === from.field);
    const src = from && srcField ? slotAt(srcField, from) : undefined;
    const spot = dropSpot(f, col, row, src ?? {}, src);
    if (!spot) return null;
    const result = src && srcField ? swapInto(srcField, src, f, spot) : replaceAt(f, gameId, spot);
    return result && { ...result, landing: { field: f.id, ...result.landing } };
  }

  function onSlotOver(e: DragEvent, f: BoardField, col: number, row: number) {
    const plan = planDrop(f, col, row);
    landing = plan?.landing ?? null;
    if (plan) e.preventDefault();
  }

  function onSlotDrop(e: DragEvent, f: BoardField, col: number, row: number) {
    e.preventDefault();
    const plan = planDrop(f, col, row);
    for (const [field, slots] of plan?.slots ?? []) field.slots = slots;
    unpick();
    dragEnd();
  }

  function dropOnPool(e: DragEvent) {
    e.preventDefault();
    const from = dragged?.from;
    const src = from && draft?.fields.find((x) => x.id === from.field);
    if (src) take(src, from);
    dragEnd();
  }

  function take(f: BoardField, at: { col: number; row: number }) {
    f.slots = f.slots.filter((s) => s.col !== at.col || s.row !== at.row);
    unpick();
  }

  function removeTile(f: BoardField, tile: Tile) {
    const n = tile.games.length;
    if (n > 1 && !confirm(t("Switcher mit {n} Spielen aus dem Feld nehmen?", { n }))) return;
    take(f, tile);
  }

  /** Tries sizes a field may grow to, starting with those that disturb least. */
  function growing<T>(f: BoardField, attempt: (fits: (cols: number, rows: number) => boolean) => T | null): T | null {
    const inWindow = (cols: number) => cols === f.cols || colsW(cols) <= maxW(left(f));
    return (
      attempt((cols, rows) => inWindow(cols) && !touching(f, cols, rows).length) ??
      // Nothing free around it: other fields move down.
      attempt((cols) => cols === f.cols) ??
      attempt(() => true)
    );
  }

  /** Gives a tile another size and returns it, or null if there is no room. */
  function reshape(f: BoardField, slot: BoardSlot, format: Format, anchored = false): BoardSlot | null {
    const out = growing(f, (fits) => resizeIn(f, slot, format, fits, anchored));
    const tile = out?.slots.at(-1);
    if (!out || !tile) return null;
    Object.assign(f, out);
    makeRoom(f);
    return tile;
  }

  function resizeTile(f: BoardField, at: { col: number; row: number }, size: TileSize) {
    const slot = slotAt(f, at);
    if (!slot || (slot.size ?? "normal") === size) return;
    const tile = reshape(f, slot, { size });
    if (!tile) return app.error(t("In diesem Feld ist kein Platz für diese Größe"));
    const open = listing;
    unpick();
    if (open) listing = { field: f.id, col: tile.col, row: tile.row };
  }

  /** Pulls a band to another length by its corner, in whole slots. Each step
   * starts from how the board was before, so pulling back undoes it all. */
  function pullBand(e: PointerEvent, f: BoardField, tile: Tile) {
    if (!draft || e.button !== 0) return;
    e.preventDefault();
    unpick();
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    const flow = tile.flow ?? "single";
    const before = $state.snapshot(draft.fields);
    const own = span(tile);
    const step = { x: CW + GAP, y: slotH(f) + GAP };
    const least = { cols: flow === "horizontal" ? 2 : 1, rows: flow === "vertical" ? 2 : 1 };
    let now = own;
    dragging = { id: f.id, mode: "band", blocked: false };
    const pull = (to: typeof now) => {
      for (const o of draft?.fields ?? []) Object.assign(o, structuredClone(before.find((b) => b.id === o.id)));
      if (to.cols === own.cols && to.rows === own.rows) return true;
      const slot = slotAt(f, tile);
      return !!slot && !!reshape(f, slot, bandFormat(flow, to.cols, to.rows), true);
    };
    const move = (ev: PointerEvent) => {
      const to = {
        cols: Math.min(MAX_FIELD_COLS, Math.max(least.cols, own.cols + Math.round((ev.clientX - e.clientX) / step.x))),
        rows: Math.min(MAX_FIELD_ROWS, Math.max(least.rows, own.rows + Math.round((ev.clientY - e.clientY) / step.y))),
      };
      if (to.cols === now.cols && to.rows === now.rows) return;
      // No room: it keeps the last size that had some.
      if (pull(to)) now = to;
      else pull(now);
    };
    const up = () => {
      dragging = null;
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
      el.removeEventListener("pointercancel", up);
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", up);
  }

  // ---- switchers -------------------------------------------------------------

  /** Tiles marked for a switcher, all in one field, as "col:row". */
  let picked = $state<{ field: string; at: string[] } | null>(null);
  /** The switcher whose games are listed. */
  let listing = $state<{ field: string; col: number; row: number } | null>(null);

  const isPicked = (f: BoardField, at: string) => picked?.field === f.id && picked.at.includes(at);
  let pickedField = $derived(draft?.fields.find((f) => f.id === picked?.field));
  let pickedTiles = $derived(pickedField?.slots.filter((s) => picked?.at.includes(`${s.col}:${s.row}`)) ?? []);
  let pickedGames = $derived(new Set(pickedTiles.flatMap(gamesOf)).size);

  /** Also closes the list: what they point at may have moved. */
  function unpick() {
    picked = null;
    listing = null;
    marked = [];
  }

  function pick(f: BoardField, at: string) {
    const now = picked?.field === f.id ? picked.at : [];
    const next = now.includes(at) ? now.filter((x) => x !== at) : [...now, at];
    marked = [];
    picked = next.length ? { field: f.id, at: next } : null;
  }

  function makeSwitcher() {
    const f = pickedField;
    if (!f || pickedGames < 2) return;
    const [first] = [...pickedTiles].sort((a, b) => a.row - b.row || a.col - b.col);
    f.slots = group(f, pickedTiles);
    unpick();
    // Offers the ways it can show its games.
    listing = { field: f.id, col: first.col, row: first.row };
  }

  /** Changes how a switcher shows its games, and its size if that does not
   * suit the new way. */
  function setFlow(f: BoardField, slot: BoardSlot, flow: Flow) {
    if ((slot.flow ?? "single") === flow) return;
    const sizes = sizesFor(flow);
    if (sizes.some((s) => s.id === (slot.size ?? "normal"))) {
      slot.flow = flow;
      return;
    }
    const tile = reshape(f, slot, { size: sizes[0].id });
    if (!tile) return app.error(t("In diesem Feld ist kein Platz für diese Größe"));
    const placed = slotAt(f, tile);
    if (placed) placed.flow = flow;
    listing = { field: f.id, col: tile.col, row: tile.row };
  }

  /** Puts games of a switcher back into the field, each on its own. */
  function takeOut(f: BoardField, slot: BoardSlot, games: number[]) {
    const out = growing(f, (fits) => release(f, slot, games, fits));
    if (!out) return app.error(t("In diesem Feld ist kein Platz für alle Spiele"));
    Object.assign(f, out);
    makeRoom(f);
  }

  function split(f: BoardField, at: { col: number; row: number }) {
    const slot = slotAt(f, at);
    if (slot) takeOut(f, slot, gamesOf(slot).slice(1));
    unpick();
  }

  /** The game each switcher shows, by tile. */
  let showing = $state<Record<string, number>>({});
  const shownGame = (key: string, games: Game[]) => games.find((g) => g.id === showing[key]) ?? games[0];

  /** The tiles under the pointer and with the keyboard focus. */
  let pointed = $state<string | null>(null);
  let focused = $state<string | null>(null);

  function show(key: string, game: Game) {
    showing[key] = game.id;
    if (pointed === key || focused === key) aim({ key, game });
  }

  // ---- background of the game under the pointer --------------------------------

  /** Passing over a game does nothing; only staying on it does. */
  const FOLLOW_AFTER = 250;
  /** Long enough to cross the gaps between games. */
  const RETURN_AFTER = 600;

  type Place = { key: string; game: Game };
  /** The game in the spotlight, and its place, as it may be shown twice. */
  let spot = $state.raw<Place | null>(null);
  let gameShown = $state(false);
  let gameCovers = $state(false);
  let spotTimer: ReturnType<typeof setTimeout> | undefined;
  let follows = $derived(!!shown?.followGame && !editing && !prefersReducedMotion.current);

  function aim(next: Place | null) {
    clearTimeout(spotTimer);
    if (next && !follows) return;
    spotTimer = setTimeout(() => (spot = next), next ? FOLLOW_AFTER : RETURN_AFTER);
  }
  function dropSpotlight() {
    clearTimeout(spotTimer);
    spot = null;
  }
  $effect(() => {
    if (!follows) dropSpotlight();
  });
  onDestroy(() => clearTimeout(spotTimer));

  // Leave edit mode when switching to another board.
  $effect(() => {
    void id;
    untrack(() => {
      endEdit();
      showing = {};
      dropSpotlight();
    });
  });
</script>

<svelte:window onkeydown={onKey} />

{#if shown}
  <div class="board-screen" class:has-bg={!!shown.background || gameShown}>
    {#if shown.background}
      <BoardBackdrop bg={shown.background} paused={gameCovers} />
    {/if}
    <GameBackdrop game={spot?.game ?? null} bind:shown={gameShown} bind:covered={gameCovers} />
    <main class="scroll" bind:clientWidth={mainW}>
      <div class="bar">
        {#if draft}
          <input class="name-input" bind:value={draft.name} aria-label={t("Name des Boards")} />
          <span class="badge">{t("Bearbeiten")}</span>
          <span class="spacer"></span>
          <button class="btn" onclick={() => addField()}><Icon name="plus" size={16} />{t("Feld hinzufügen")}</button>
          <select
            class="input collection-pick"
            aria-label={t("Feld hinzufügen, das sich selbst füllt")}
            onchange={(e) => {
              const v = e.currentTarget.value;
              e.currentTarget.value = "";
              if (v) addField(v);
            }}>
            <option value="">{t("Automatisches Feld …")}</option>
            {#if app.collections.length}
              <optgroup label={t("Sammlungen")}>
                {#each app.collections as c (c.id)}
                  <option value="c{c.id}">{c.name}</option>
                {/each}
              </optgroup>
            {/if}
            <optgroup label={t("Status")}>
              {#each STATUSES.filter((s) => s.id !== "none") as s (s.id)}
                <option value="s{s.id}">{t(s.label)}</option>
              {/each}
            </optgroup>
          </select>
          <span class="bg-wrap">
            <button class="btn" class:active={pickingBg} onclick={() => (pickingBg = !pickingBg)}><Icon name="image" size={16} />{t("Hintergrund")}</button>
            {#if pickingBg}
              <BackgroundPicker
                value={draft.background ?? null}
                follow={draft.followGame}
                onchange={(bg) => draft && (draft.background = bg)}
                onfollow={(on) => draft && (draft.followGame = on)}
                onclose={() => (pickingBg = false)} />
            {/if}
          </span>
          <button class="btn" onclick={undo} disabled={!steps.any} title={t("Letzte Aktion rückgängig machen (Strg+Z)")}><Icon name="undo" size={16} />{t("Rückgängig")}</button>
          <button class="btn" onclick={endEdit}>{t("Abbrechen")}</button>
          <button class="btn primary" onclick={save} disabled={saving || !draft.name.trim()}>{saving ? t("Speichert …") : t("Fertig")}</button>
        {:else}
          <h1>{shown.name}</h1>
          <span class="muted">{shown.fields.length === 1 ? t("1 Feld") : t("{n} Felder", { n: shown.fields.length })} · {filled === 1 ? t("1 Platz belegt") : t("{n} Plätze belegt", { n: filled })}</span>
          <span class="spacer"></span>
          <button class="btn" onclick={startEdit}><Icon name="edit" size={16} />{t("Bearbeiten")}</button>
        {/if}
      </div>

      {#if editing}
        <p class="muted hint">{t("Spiele aus der Liste rechts in einen Platz ziehen, Felder am Griff verschieben und an der Ecke größer ziehen. Leere Plätze bleiben als Lücke.")} {t("Mehrere Spiele anklicken, um sie zu einem Switcher zusammenzufassen.")} {t("Mehrere Felder am Griff anklicken, um sie auszurichten.")}</p>
      {/if}

      {#if !shown.fields.length && !editing}
        <div class="empty">
          <p class="muted">{t("Dieses Board ist noch leer.")}</p>
          <button class="btn primary" onclick={() => { startEdit(); addField(); }}><Icon name="plus" size={16} />{t("Erstes Feld anlegen")}</button>
        </div>
      {/if}

      <div class="canvas" class:editing style="width: {canvasW}px; height: {canvasH}px; --cw: {CW}px; --gap: {GAP}px; --pad: {PAD}px; --head: {HEAD}px; --step: {STEP}px">
        {#each shown.fields as f (f.id)}
          <section
            class="field {f.style ?? "standard"}"
            class:styling={styling === f.id || listing?.field === f.id}
            class:dragging={dragging?.id === f.id}
            class:chosen={marked.includes(f.id)}
            class:blocked={dragging?.id === f.id && dragging.blocked}
            style="left: {left(f)}px; top: {top(f)}px; width: {fieldW(f)}px; height: {fieldH(f)}px{washOf(f) ? `; background-image: ${washOf(f)}` : ''}{borderOf(f) ? `; --edge: ${borderOf(f)}` : ''}" aria-label={f.title || t("Feld")}>
            <header>
              {#if editing}
                <button class="handle" class:on={marked.includes(f.id)} aria-pressed={marked.includes(f.id)} onpointerdown={(e) => startDrag(e, f, "move")} onclick={() => mark(f)} aria-label={t("Feld verschieben oder auswählen")} title={t("Ziehen zum Verschieben, klicken zum Auswählen")}>
                  <Icon name="grip" size={18} />
                </button>
                <input class="title-input" bind:value={f.title} placeholder={t("Titel")} aria-label={t("Titel des Felds")} />
                {#if auto(f)}<span class="badge small" title={t("Füllt sich von selbst")}>{autoLabel(f)}</span>{/if}
                <span class="muted size">{f.cols} × {f.rows}</span>
                <button class="icon-btn" class:on={styling === f.id} aria-expanded={styling === f.id} onclick={() => { styling = styling === f.id ? null : f.id; listing = null; }} aria-label={t("Stil des Felds")} title={t("Stil des Felds")}><Icon name="palette" size={16} /></button>
                <button class="icon-btn" onclick={() => removeField(f)} aria-label={t("Feld entfernen")} title={t("Feld entfernen")}><Icon name="trash" size={15} /></button>
              {:else}
                <h2>{f.title}</h2>
                {@const n = gameCount(f)}
                <span class="muted">{n === 1 ? t("1 Spiel") : t("{n} Spiele", { n })}</span>
              {/if}
            </header>
            {#if editing && styling === f.id}
              <FieldStylePicker
                field={f}
                onall={() => {
                  for (const o of draft?.fields ?? []) Object.assign(o, { style: f.style, borderColor: f.borderColor });
                }}
                onclose={() => (styling = null)} />
            {/if}
            {#if editing && listing?.field === f.id}
              {@const at = listing}
              {@const slot = slotAt(f, at)}
              {#if slot?.others?.length}
                <SwitcherGames
                  games={gamesOf(slot).flatMap((id) => app.byId.get(id) ?? [])}
                  flow={slot.flow ?? "single"}
                  size={slot.size ?? "normal"}
                  onflow={(flow) => setFlow(f, slot, flow)}
                  onsize={(size) => resizeTile(f, at, size)}
                  ontake={(g) => takeOut(f, slot, [g.id])}
                  onsplit={() => split(f, at)}
                  onclose={() => (listing = null)} />
              {/if}
            {/if}
            <div class="slots" class:scrolls={scrolls(f)} use:sideScroll style="grid-template-columns: repeat({gridCols(f)}, var(--cw)); grid-template-rows: repeat({f.rows}, {slotH(f)}px)">
              {#each cells(f) as tile (`${tile.col}:${tile.row}`)}
                {@const { col, row, size, games, flow } = tile}
                {@const sp = span(tile)}
                {@const key = `${f.id}:${col}:${row}`}
                {@const g = editing ? games[0] : shownGame(key, games)}
                <div
                  class="slot"
                  class:filled={!!g}
                  style="grid-area: {row + 1} / {col + 1} / span {sp.rows} / span {sp.cols}"
                  role="listitem"
                  ondragover={(e) => {
                    const r = e.currentTarget.getBoundingClientRect();
                    onSlotOver(e, f, col + Math.floor(((e.clientX - r.left) / r.width) * sp.cols), row + Math.floor(((e.clientY - r.top) / r.height) * sp.rows));
                  }}
                  ondragleave={(e) => !e.currentTarget.contains(e.relatedTarget as Node | null) && (landing = null)}
                  ondrop={(e) => {
                    const r = e.currentTarget.getBoundingClientRect();
                    onSlotDrop(e, f, col + Math.floor(((e.clientX - r.left) / r.width) * sp.cols), row + Math.floor(((e.clientY - r.top) / r.height) * sp.rows));
                  }}>
                  {#if g}
                    {@const aura = auraFor(g)}
                    {@const large = size !== "normal"}
                    {@const several = games.length > 1}
                    {@const band = several && (flow === "horizontal" || flow === "vertical")}
                    {@const marked = editing && isPicked(f, `${col}:${row}`)}
                    {@const soft = several && !editing && !prefersReducedMotion.current}
                    {#snippet art()}
                      {#key g.id}
                        <!-- The old game stays below until the new one covers it. -->
                        <span class="layer" class:dim={!g.installed} in:fade={{ duration: soft ? 600 : 0 }} out:fade={{ delay: soft ? 300 : 0, duration: soft ? 400 : 0 }}>
                          <Cover game={g} showBadge={false} radius={large ? 14 : 10} fill wide={size === "banner"} title={!large} />
                          {#if large || !editing}
                            <span class="caption {size}"><span class="cname">{g.name}</span><span class="cline">{!g.installed ? t("Nicht installiert") : large ? playedLine(g) : playtimeOf(g)}</span></span>
                          {/if}
                        </span>
                      {/key}
                    {/snippet}
                    {#snippet pane(game: Game, at: string, twin: boolean)}
                      <div
                        class="pane"
                        role="presentation"
                        onpointerenter={() => aim({ key: `${key}#${at}`, game })}
                        onpointerleave={() => aim(null)}
                        onfocusin={(e) => (e.target as Element).matches(":focus-visible") && aim({ key: `${key}#${at}`, game })}>
                        {#if editing}
                          <Cover {game} showBadge={false} radius={10} fill />
                        {:else}
                          <button class="open" tabindex={twin ? -1 : 0} onclick={() => app.openGame(game.id)} aria-label={t("{name} öffnen", { name: game.name })}>
                            <span class="layer" class:dim={!game.installed}>
                              <Cover {game} showBadge={false} radius={10} fill />
                              <span class="caption normal"><span class="cname">{game.name}</span><span class="cline">{game.installed ? playtimeOf(game) : t("Nicht installiert")}</span></span>
                            </span>
                          </button>
                          {@render start(game, twin)}
                        {/if}
                      </div>
                    {/snippet}
                    {#snippet start(game: Game, twin = false)}
                      <button class="play" tabindex={twin ? -1 : 0} onclick={() => app.launch(game.id)} aria-label={t("{name} spielen", { name: game.name })} title={t("Spielen")}>
                        <svg aria-hidden="true" width="17" height="17" viewBox="0 0 24 24" fill="currentColor"><path d="M7 4v16l13-8z" /></svg>
                      </button>
                    {/snippet}
                    {#snippet running()}
                      <Band
                        {games}
                        {pane}
                        vertical={flow === "vertical"}
                        lanes={flow === "vertical" ? sp.cols : sp.rows}
                        shown={flow === "vertical" ? sp.rows : sp.cols}
                        gap={GAP}
                        held={pointed === key || focused === key}
                        fixed={editing} />
                    {/snippet}
                    <div
                      class="game"
                      class:several
                      class:marked
                      class:band
                      class:glow={!!aura && !band}
                      class:back={gameShown && spot && spot.key.split("#")[0] !== key}
                      style="--radius: {large ? 14 : 10}px{aura ? `; --aura: ${rgba(aura, 1)}` : ''}"
                      draggable={editing && !auto(f)}
                      ondragstart={(e) => dragGame(e, g.id, { field: f.id, col, row, size })}
                      ondragend={dragEnd}
                      onpointerenter={() => {
                        pointed = key;
                        // In a band, each cover does this itself.
                        if (!band) aim({ key, game: g });
                      }}
                      onpointerleave={() => {
                        pointed = null;
                        aim(null);
                      }}
                      onfocusin={(e) => {
                        if (!(e.target as Element).matches(":focus-visible")) return;
                        focused = key;
                        if (!band) aim({ key, game: g });
                      }}
                      onfocusout={() => {
                        focused = null;
                        aim(null);
                      }}
                      role="presentation">
                      {#if editing}
                        {#if band}{@render running()}{:else}{@render art()}{/if}
                        {#if !auto(f)}
                          <button class="pick" aria-pressed={marked} onclick={() => pick(f, `${col}:${row}`)} aria-label={t("{name} auswählen", { name: several ? t("Switcher mit {n} Spielen", { n: games.length }) : g.name })}>
                            {#if marked}<span class="tick"><Icon name="check" size={20} stroke={3} /></span>{/if}
                          </button>
                          {#if several}
                            {@const open = listing?.field === f.id && listing.col === col && listing.row === row}
                            <span class="switcher">
                              <button aria-expanded={open} onclick={() => { listing = open ? null : { field: f.id, col, row }; styling = null; }} aria-label={t("Spiele im Switcher")} title={t("Spiele im Switcher")}><Icon name="layers" size={15} />{games.length}</button>
                              <button onclick={() => split(f, { col, row })} title={t("Switcher auflösen")}>{t("Auflösen")}</button>
                            </span>
                          {/if}
                          <button class="remove" onclick={() => removeTile(f, tile)} aria-label={several ? t("Switcher aus dem Feld nehmen") : t("{name} aus dem Feld nehmen", { name: g.name })} title={t("Entfernen")}><Icon name="close" size={14} /></button>
                          <span class="sizes" role="group" aria-label={t("Größe von {name}", { name: g.name })}>
                            {#each sizesFor(flow) as s (s.id)}
                              <button class:on={s.id === size} aria-pressed={s.id === size} onclick={() => resizeTile(f, { col, row }, s.id)} aria-label={t(s.label)} title={t(s.label)}><Icon name={s.icon} size={16} /></button>
                            {/each}
                          </span>
                          {#if band}
                            <!-- Draggable itself, or the tile would be dragged instead. -->
                            <button
                              class="resize"
                              draggable="true"
                              ondragstart={(e) => {
                                e.preventDefault();
                                e.stopPropagation();
                              }}
                              onpointerdown={(e) => pullBand(e, f, tile)}
                              aria-label={t("Länge des Bands ändern")}
                              title={t("Länge ändern")}></button>
                          {/if}
                        {/if}
                      {:else if band}
                        {@render running()}
                        <span class="veil"></span>
                      {:else}
                        <Tilt degrees={large ? 3.3 : 10} zoom={large ? 1.02 : 1.07} radius={large ? 14 : 10}>
                          <button class="open" onclick={() => (app.openGame(g.id))} aria-label={t("{name} öffnen", { name: g.name })}>
                            {@render art()}
                            <span class="veil"></span>
                          </button>
                          {#snippet overlay()}
                            {#if several}
                              <Switcher {games} index={games.indexOf(g)} wide={size === "banner"} held={pointed === key || focused === key} onshow={(game) => show(key, game)} />
                            {/if}
                            {@render start(g)}
                          {/snippet}
                        </Tilt>
                      {/if}
                    </div>
                  {:else if editing && !auto(f)}
                    <span class="plus" aria-hidden="true">+</span>
                  {/if}
                </div>
              {/each}
              {#if landing?.field === f.id}
                {@const sp = span(landing)}
                <div class="landing" style="grid-area: {landing.row + 1} / {landing.col + 1} / span {sp.rows} / span {sp.cols}"></div>
              {/if}
            </div>
            {#if editing}
              <button class="resize" onpointerdown={(e) => startDrag(e, f, "resize")} aria-label={t("Feldgröße ändern")} title={t("Größe ändern")}></button>
            {/if}
          </section>
        {/each}
        {#each lines as line}
          <div class="line" style="left: {line.l - 1}px; top: {line.t - 1}px; width: {line.w + 2}px; height: {line.h + 2}px"></div>
        {/each}
      </div>
    </main>

    {#if picked}
      <div class="pickbar" role="toolbar" aria-label={t("Ausgewählte Spiele")}>
        <span role="status">{pickedGames === 1 ? t("1 ausgewählt") : t("{n} ausgewählt", { n: pickedGames })}</span>
        <button class="btn primary" disabled={pickedTiles.length < 2 || pickedGames < 2} onclick={makeSwitcher}><Icon name="layers" size={16} />{t("Zu Switcher zusammenfassen")}</button>
        <button class="btn icon" onclick={unpick} aria-label={t("Auswahl aufheben")} title={t("Auswahl aufheben")}><Icon name="close" size={16} /></button>
      </div>
    {/if}

    {#if marked.length}
      <div class="pickbar" role="toolbar" aria-label={t("Felder ausrichten")}>
        <span role="status">{marked.length === 1 ? t("1 Feld ausgewählt") : t("{n} Felder ausgewählt", { n: marked.length })}</span>
        <span class="arrange">
          {#each ARRANGE as a (a.id)}
            <button class="icon-btn" disabled={!arranged(a.id)} onclick={() => align(a.id)} aria-label={t(a.label)} title={t(a.label)}><Icon name={a.icon} size={20} /></button>
          {/each}
        </span>
        <button class="btn icon" onclick={unpick} aria-label={t("Auswahl aufheben")} title={t("Auswahl aufheben")}><Icon name="close" size={16} /></button>
      </div>
    {/if}

    {#if editing}
      <aside
        class="pool"
        aria-label={t("Spiele")}
        ondragover={(e) => e.dataTransfer?.types.includes(SLOT_MIME) && e.preventDefault()}
        ondrop={dropOnPool}>
        <h2>{t("Spiele")}</h2>
        <input class="input" type="search" placeholder={t("Suchen …")} bind:value={search} />
        <p class="muted small">{t("Ein Spiel darf in mehreren Feldern und Boards stehen. Zum Entfernen hierher zurückziehen.")}</p>
        <ul class="scroll">
          {#each pool as g (g.id)}
            <li draggable="true" ondragstart={(e) => dragGame(e, g.id)}>
              <span class="mini"><Cover game={g} showBadge={false} radius={5} /></span>
              <span class="pname" title={g.name}>{g.name}</span>
            </li>
          {/each}
        </ul>
      </aside>
    {/if}
  </div>
{:else}
  <main class="scroll"><p class="muted">{t("Dieses Board gibt es nicht mehr.")}</p></main>
{/if}

<style>
  .board-screen {
    position: relative;
    flex: 1;
    min-width: 0;
    display: flex;
    height: 100vh;
  }
  .board-screen > main,
  .board-screen > aside {
    position: relative;
    z-index: 1;
  }
  /* Above the game list, so the background picker can reach over it. */
  .board-screen > main {
    z-index: 2;
  }
  .bg-wrap {
    position: relative;
  }
  /* Over a background, fields turn to frosted glass. */
  .field {
    transition: background-color 0.45s;
  }
  .has-bg .field {
    background-color: color-mix(in srgb, var(--surface) 62%, transparent);
    backdrop-filter: blur(14px) saturate(1.2);
    border-color: rgb(255 255 255 / 0.08);
  }
  .has-bg .bar .btn:not(.primary):not(.active) {
    background: color-mix(in srgb, var(--bg) 60%, transparent);
  }
  main {
    flex: 1;
    min-width: 0;
    overflow: auto;
    padding: 36px 48px;
    display: flex;
    flex-direction: column;
    gap: 28px;
  }
  .bar {
    display: flex;
    align-items: center;
    gap: 14px;
    flex-wrap: wrap;
  }
  h1 {
    font-size: 28px;
  }
  .name-input {
    font-family: var(--font-display);
    font-size: 26px;
    font-weight: 600;
    background: transparent;
    border: 0;
    border-bottom: 2px solid var(--accent);
    color: var(--text);
    padding: 2px 0;
    min-width: 0;
    width: 320px;
    outline: none;
  }
  .badge {
    padding: 5px 12px;
    border-radius: 999px;
    background: var(--surface-3);
    font-size: 13px;
    font-weight: 600;
  }
  .hint {
    font-size: 14px;
    margin: -16px 0 0;
  }
  .spacer {
    flex: 1;
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 12px;
  }
  .canvas {
    position: relative;
    flex-shrink: 0;
    min-width: 100%;
  }
  .canvas.editing {
    background-image: radial-gradient(circle, var(--border) 1px, transparent 1px);
    background-size: var(--step) var(--step);
  }
  .field {
    position: absolute;
    box-sizing: border-box;
    padding: 0 var(--pad) var(--pad);
    border-radius: 18px;
    background: var(--surface);
    border: 1px solid var(--border);
  }
  /* Frosted glass, also without a background behind it. */
  .field.glass {
    background-color: color-mix(in srgb, var(--surface-2) 42%, transparent);
    /* Darker behind bright pictures, so the title stays readable. */
    backdrop-filter: blur(20px) saturate(1.35) brightness(0.62);
    border-color: rgb(255 255 255 / 0.13);
    box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.08);
  }
  /* Only title and covers. */
  .field.bare {
    background: none;
    backdrop-filter: none;
    border-color: transparent;
  }
  .field.glass header > .muted {
    color: var(--text-2);
  }
  .field.bare h2 {
    /* Room for the shadow, which would be cut off. */
    margin: -24px;
    padding: 24px;
  }
  .field.bare header > .muted {
    /* Above the title's shadow. */
    position: relative;
  }
  .field.bare h2,
  .field.bare header > .muted,
  .has-bg .bar h1,
  .has-bg .bar > .muted {
    color: #fff;
    text-shadow:
      0 1px 2px rgb(0 0 0 / 0.95),
      0 0 10px rgb(0 0 0 / 0.85),
      0 0 24px rgb(0 0 0 / 0.75);
  }
  /* A ring that lies over the normal border. */
  .field.border::after {
    content: "";
    position: absolute;
    inset: -1px;
    padding: 2px;
    border-radius: 18px;
    background: var(--edge, var(--accent));
    mask:
      linear-gradient(#000 0 0) content-box exclude,
      linear-gradient(#000 0 0);
    pointer-events: none;
  }
  .editing .field {
    border: 2px dashed var(--border-strong);
  }
  .has-bg .editing .field {
    border-color: rgb(255 255 255 / 0.35);
  }
  .field.styling {
    z-index: 4;
  }
  .field {
    display: flex;
    flex-direction: column;
    /* Keeps the cover glow above the field's own background. */
    isolation: isolate;
  }
  .game.glow::before {
    content: "";
    position: absolute;
    inset: 2px -8px -10px;
    border-radius: 18px;
    background: var(--aura);
    filter: blur(24px);
    opacity: 0.4;
    z-index: -1;
    pointer-events: none;
    transition:
      opacity 0.2s,
      background-color 0.6s;
  }
  .game.glow:hover::before {
    opacity: 0.65;
  }
  .field.dragging {
    z-index: 5;
    box-shadow: 0 12px 32px rgb(0 0 0 / 0.45);
  }
  .field.blocked {
    border: 2px solid #ef4444;
    box-shadow:
      0 0 0 4px rgb(239 68 68 / 0.25),
      0 0 28px rgb(239 68 68 / 0.45);
  }
  .field.chosen {
    box-shadow: 0 0 0 3px var(--accent);
  }
  .line {
    position: absolute;
    z-index: 6;
    background: var(--accent);
    pointer-events: none;
  }
  .field header {
    height: var(--head);
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .field h2 {
    font-size: 19px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .field header .muted {
    font-size: 13px;
    white-space: nowrap;
  }
  .handle {
    cursor: grab;
    touch-action: none;
    border: 0;
    background: none;
    color: var(--text-muted);
    padding: 4px;
    border-radius: 6px;
    display: grid;
    place-items: center;
  }
  .handle.on {
    color: var(--on-accent);
    background: var(--accent);
  }
  .handle:active {
    cursor: grabbing;
  }
  .title-input {
    flex: 1 0 70px;
    width: 0;
    min-width: 0;
    font-family: var(--font-display);
    font-size: 18px;
    font-weight: 600;
    background: transparent;
    border: 0;
    border-bottom: 2px solid var(--accent);
    color: var(--text);
    outline: none;
  }
  .size {
    margin-left: auto;
  }
  .icon-btn {
    border: 0;
    background: none;
    color: var(--text-muted);
    padding: 4px;
    border-radius: 6px;
    display: grid;
    place-items: center;
  }
  .icon-btn.on,
  .icon-btn:hover {
    color: var(--text);
    background: var(--surface-3);
  }
  .slots {
    flex: 1;
    display: grid;
    gap: var(--gap);
    /* "safe": a field that scrolls starts at its left edge, not cut off. */
    justify-content: safe center;
    align-content: start;
  }
  .slots.scrolls {
    overflow-x: auto;
    padding-bottom: 6px;
    scrollbar-width: thin;
    scrollbar-color: var(--border-strong) transparent;
  }
  /* Such a field cuts off what sticks out: this gives leaning covers and
     their glow room without moving anything. */
  .canvas:not(.editing) .slots.scrolls {
    margin: -24px calc(-1 * var(--pad)) 0;
    padding: 24px var(--pad) 6px;
  }
  .collection-pick {
    width: auto;
    min-width: 180px;
  }
  .badge.small {
    padding: 3px 9px;
    font-size: 12px;
    white-space: nowrap;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .slot {
    position: relative;
    border-radius: 10px;
  }
  .editing .slot:not(.filled) {
    border: 2px dashed var(--border-strong);
    display: grid;
    place-items: center;
  }
  /* The whole area a dragged game will take. */
  .landing {
    pointer-events: none;
    z-index: 2;
    border-radius: 12px;
    outline: 3px solid var(--accent);
    outline-offset: 2px;
    background: color-mix(in srgb, var(--accent) 28%, transparent);
  }
  .caption {
    position: absolute;
    inset: auto 0 0;
    padding: 56px 20px 18px;
    border-radius: 0 0 14px 14px;
    background: linear-gradient(0deg, rgb(8 9 12 / 0.88) 0%, rgb(8 9 12 / 0.55) 55%, transparent 100%);
    display: flex;
    flex-direction: column;
    gap: 5px;
    text-align: left;
    color: #fff;
    pointer-events: none;
  }
  .cname {
    font-family: var(--font-display);
    font-size: 24px;
    font-weight: 600;
    line-height: 1.1;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
  }
  .big .cname {
    font-size: 30px;
  }
  .cline {
    font-size: 13px;
    color: #e4e2df;
  }
  /* On small covers only while they are pointed at. */
  .caption.normal {
    padding: 44px 12px 12px;
    border-radius: 0 0 10px 10px;
    gap: 2px;
    opacity: 0;
    transition: opacity 0.2s;
  }
  .normal .cname {
    font-size: 15px;
  }
  .normal .cline {
    font-size: 12px;
  }
  .game:not(.band):hover .caption.normal,
  .pane:hover .caption.normal,
  .open:focus-visible .caption.normal {
    opacity: 1;
  }
  /* The caption names the game then. */
  .game:not(.band):hover .open :global(.title),
  .pane:hover .open :global(.title),
  .open:focus-visible :global(.title) {
    opacity: 0;
  }
  .sizes {
    position: absolute;
    left: 6px;
    top: 6px;
    display: flex;
    padding: 2px;
    border-radius: 10px;
    background: rgba(10, 11, 14, 0.85);
  }
  .sizes button {
    width: 25px;
    height: 24px;
    padding: 0;
    border: 0;
    border-radius: 7px;
    background: none;
    color: #fff;
    display: grid;
    place-items: center;
  }
  .sizes button:hover {
    background: rgba(255, 255, 255, 0.16);
  }
  .sizes button.on {
    background: var(--accent);
    color: var(--on-accent);
  }
  .pick {
    position: absolute;
    inset: 0;
    padding: 0;
    border: 0;
    border-radius: var(--radius);
    background: none;
    cursor: inherit;
    display: grid;
    place-items: center;
  }
  .pick:hover {
    box-shadow: inset 0 0 0 2px rgb(255 255 255 / 0.5);
  }
  .marked .pick {
    background: color-mix(in srgb, var(--accent) 24%, transparent);
    box-shadow: 0 0 0 3px var(--accent);
  }
  .tick {
    width: 38px;
    height: 38px;
    border-radius: 999px;
    background: var(--accent);
    color: var(--on-accent);
    display: grid;
    place-items: center;
  }
  .switcher {
    position: absolute;
    left: 6px;
    right: 6px;
    bottom: 6px;
    display: flex;
    gap: 2px;
    padding: 2px;
    border-radius: 10px;
    background: rgba(10, 11, 14, 0.85);
    max-width: 150px;
  }
  .switcher button {
    height: 26px;
    padding: 0 7px;
    border: 0;
    border-radius: 7px;
    background: none;
    color: #fff;
    font-size: 13px;
    font-weight: 600;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
  }
  .switcher button:last-child {
    flex: 1;
  }
  .switcher button:hover,
  .switcher button[aria-expanded="true"] {
    background: rgba(255, 255, 255, 0.16);
  }
  /* Room for the buttons below. */
  .editing .several .caption {
    padding-bottom: 46px;
  }
  .pickbar {
    position: absolute;
    left: calc((100% - 320px) / 2);
    bottom: 24px;
    transform: translateX(-50%);
    z-index: 3;
    width: max-content;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 12px 14px 12px 20px;
    border-radius: 18px;
    background: var(--surface-2);
    border: 1px solid var(--border-strong);
    box-shadow: 0 18px 50px rgb(0 0 0 / 0.55);
    font-weight: 600;
  }
  .arrange {
    display: flex;
    gap: 2px;
  }
  .arrange .icon-btn {
    padding: 7px;
    color: var(--text);
  }
  .arrange .icon-btn:disabled {
    opacity: 0.3;
    background: none;
  }
  /* Between aligning and spreading. */
  .arrange .icon-btn:nth-child(4),
  .arrange .icon-btn:nth-child(7) {
    margin-left: 10px;
  }
  .pickbar .btn.icon {
    padding: 9px;
  }
  .plus {
    color: var(--text-muted);
    font-size: 26px;
  }
  .game {
    position: relative;
    height: 100%;
  }
  /* Steps back while another game has the spotlight. Inside the leaning
     cover, or its enlarged edge would stick out as a rim. */
  .veil {
    position: absolute;
    inset: 0;
    border-radius: var(--radius);
    background: rgb(6 7 10 / 0.34);
    opacity: 0;
    transition: opacity 0.45s;
    pointer-events: none;
  }
  .game.back .veil {
    opacity: 1;
  }
  /* The game pointed at comes forward at once, not only with its background. */
  .game:hover .veil,
  .game:has(:focus-visible) .veil {
    opacity: 0;
    transition-duration: 0.2s;
  }
  .pane {
    position: relative;
    height: 100%;
  }
  .layer {
    position: absolute;
    inset: 0;
  }
  .layer.dim :global(.cover) {
    opacity: 0.45;
    filter: grayscale(0.8);
  }
  .editing .game {
    cursor: grab;
  }
  .open {
    padding: 0;
    border: 0;
    background: none;
    position: relative;
    display: block;
    width: 100%;
    height: 100%;
    border-radius: 10px;
  }
  /* The leaning cover lies over its neighbours. */
  .slot:hover,
  .slot:has(:focus-visible) {
    z-index: 1;
  }
  .play {
    position: absolute;
    right: 8px;
    top: 8px;
    width: 42px;
    height: 42px;
    box-shadow: 0 4px 14px rgb(0 0 0 / 0.45);
    border-radius: 999px;
    border: 0;
    background: var(--accent);
    color: var(--on-accent);
    display: grid;
    place-items: center;
    opacity: 0;
    transition: opacity 0.18s;
  }
  .game:not(.band):hover .play,
  .pane:hover .play,
  .play:focus-visible {
    opacity: 1;
  }
  .remove {
    position: absolute;
    top: 6px;
    right: 6px;
    width: 26px;
    height: 26px;
    border-radius: 8px;
    border: 0;
    background: rgba(10, 11, 14, 0.78);
    color: var(--text);
    display: grid;
    place-items: center;
  }
  .resize {
    position: absolute;
    right: 4px;
    bottom: 4px;
    width: 20px;
    height: 20px;
    border: 0;
    padding: 0;
    background: none;
    border-right: 3px solid var(--accent);
    border-bottom: 3px solid var(--accent);
    border-radius: 0 0 8px 0;
    cursor: nwse-resize;
    touch-action: none;
  }
  .game .resize {
    right: 0;
    bottom: 0;
    width: 28px;
    height: 28px;
    border-width: 0 5px 5px 0;
    border-radius: 0 0 10px 0;
    filter: drop-shadow(0 0 2px rgb(0 0 0 / 0.8));
  }
  /* Above the corner to pull. */
  .game.band .switcher {
    bottom: 34px;
  }
  .pool {
    width: 320px;
    flex-shrink: 0;
    box-sizing: border-box;
    padding: 36px 20px 20px;
    border-left: 1px solid var(--border);
    background: var(--bg-raised);
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-height: 0;
  }
  .pool h2 {
    font-size: 20px;
  }
  .small {
    font-size: 13px;
    margin: 0;
  }
  .pool ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
    flex: 1;
    min-height: 0;
  }
  .pool li {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 6px 8px;
    border-radius: 10px;
    background: var(--surface);
    cursor: grab;
  }
  .pool li:hover {
    background: var(--surface-2);
  }
  .mini {
    width: 30px;
    flex-shrink: 0;
  }
  .mini :global(.cover) {
    box-shadow: none;
  }
  .mini :global(.title) {
    display: none;
  }
  .pname {
    font-size: 14px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
