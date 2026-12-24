// A board on the screen, and everything that edits it.
import { untrack } from "svelte";
import { ARRANGE, arrange, type Arrange } from "../align";
import { api } from "../api";
import { t } from "../i18n.svelte";
import { app } from "../state.svelte";
import { gamesOf, group, release, resizeIn } from "../tiles";
import { STATUSES, sizesFor, type Board, type BoardField, type BoardSlot, type Flow, type Format, type TileSize } from "../types";
import { UndoSteps } from "../undo.svelte";
import { STEP, auto, autoGames, colsW, gameCount, left, place, top, type Tile } from "./fields";
import { BoardLayout } from "./layout.svelte";

export class BoardEditor {
  readonly #id: () => number;
  /** As it is stored. */
  board = $derived.by(() => app.boards.find((b) => b.id === this.#id()) ?? null);
  draft = $state<Board | null>(null);
  shown = $derived(this.draft ?? this.board);
  editing = $derived(this.draft !== null);
  readonly layout = new BoardLayout(() => this.shown);
  readonly steps = new UndoSteps();
  saving = $state(false);
  pickingBg = $state(false);
  /** The field whose style is being picked. */
  styling = $state<string | null>(null);
  /** The field being moved or resized, and whether it sits on another one. */
  dragging = $state<{ id: string; mode: "move" | "resize" | "band"; blocked: boolean } | null>(null);
  /** The fields marked for aligning. */
  marked = $state<string[]>([]);
  markedFields = $derived(this.draft?.fields.filter((f) => this.marked.includes(f.id)) ?? []);
  /** Whether the last press on a handle was a drag, not a click. */
  wasDrag = false;
  /** Tiles marked for a switcher, all in one field, as "col:row". */
  picked = $state<{ field: string; at: string[] } | null>(null);
  pickedField = $derived(this.draft?.fields.find((f) => f.id === this.picked?.field));
  pickedTiles = $derived(this.pickedField?.slots.filter((s) => this.picked?.at.includes(`${s.col}:${s.row}`)) ?? []);
  pickedGames = $derived(new Set(this.pickedTiles.flatMap(gamesOf)).size);
  /** The switcher whose games are listed. */
  listing = $state<{ field: string; col: number; row: number } | null>(null);

  constructor(id: () => number) {
    this.#id = id;
    $effect(() => {
      // A drag counts once it is over.
      if (!this.draft || this.dragging) return;
      const now = $state.snapshot(this.draft);
      untrack(() => this.steps.record(now));
    });
  }

  startEdit() {
    if (!this.board) return;
    this.draft = structuredClone($state.snapshot(this.board));
    this.steps.reset($state.snapshot(this.draft));
  }

  undo() {
    const before = this.dragging ? null : this.steps.undo();
    if (!before) return;
    this.draft = structuredClone(before);
    if (!this.draft.fields.some((f) => f.id === this.styling)) this.styling = null;
    this.unpick();
  }

  endEdit() {
    this.draft = null;
    this.styling = null;
    this.pickingBg = false;
    this.steps.reset(null);
    this.unpick();
  }

  async save() {
    if (!this.draft) return;
    this.saving = true;
    try {
      const saved = await api.saveBoard($state.snapshot(this.draft));
      app.boards = app.boards.map((b) => (b.id === saved.id ? saved : b));
      this.endEdit();
    } catch (e) {
      app.error(e);
    } finally {
      this.saving = false;
    }
  }

  /** The fields that `f` would touch in this place and size. */
  touching(f: BoardField, cols = f.cols, rows = f.rows, among = this.draft?.fields ?? []) {
    const a = this.layout.rect(f, cols, rows);
    return among.filter((o) => {
      if (o.id === f.id) return false;
      const b = this.layout.rect(o);
      // Keep at least one grid step between fields.
      return a.l < b.r + STEP && b.l < a.r + STEP && a.t < b.b + STEP && b.t < a.b + STEP;
    });
  }

  /** Moves the fields that a grown field touches down below it. */
  makeRoom(f: BoardField) {
    for (const o of this.touching(f)) {
      o.y = Math.ceil(this.layout.rect(f).b / STEP) + 1;
      o.dy = 0;
      this.makeRoom(o);
    }
  }

  /** `source`: what fills the field, "c" and a collection's id or "s" and a status. */
  addField(source = "") {
    if (!this.draft) return;
    const ids = new Set(this.draft.fields.map((f) => f.id));
    let n = this.draft.fields.length;
    while (ids.has(`f${n}`)) n++;
    const bottom = Math.max(0, ...this.draft.fields.map((f) => Math.ceil(this.layout.rect(f).b / STEP) + 1));
    const collection = source.startsWith("c") ? app.collections.find((c) => c.id === Number(source.slice(1))) : undefined;
    const status = STATUSES.find((s) => source === `s${s.id}`);
    const title = collection?.name ?? (status ? t(status.label) : t("Neues Feld"));
    const field: BoardField = { id: `f${n}`, title, x: 0, y: bottom, cols: 4, rows: 1, slots: [], collectionId: collection?.id ?? null, status: status?.id ?? null };
    if (auto(field)) field.cols = Math.min(Math.max(1, autoGames(field).length), 8);
    this.draft.fields.push(field);
  }

  removeField(f: BoardField) {
    if (!this.draft) return;
    if (!auto(f) && f.slots.length && !confirm(t("Feld „{name}“ mit {n} Spielen entfernen?", { name: f.title || t("ohne Titel"), n: gameCount(f) }))) return;
    this.draft.fields = this.draft.fields.filter((x) => x.id !== f.id);
    this.unpick();
  }

  retitle(f: BoardField, title: string) {
    f.title = title;
  }

  /** Marks a field for aligning, or takes the mark off. */
  mark(f: BoardField) {
    if (this.wasDrag) {
      this.wasDrag = false;
      return;
    }
    const next = this.marked.includes(f.id) ? this.marked.filter((id) => id !== f.id) : [...this.marked, f.id];
    this.unpick();
    this.marked = next;
  }

  /** The marked fields in their new places; null if nothing would change or
   * fields would touch. */
  arranged(how: Arrange): BoardField[] | null {
    if (!this.draft || this.markedFields.length < (how.startsWith("spread") ? 3 : 2)) return null;
    const to = arrange(this.markedFields.map((f) => this.layout.rect(f)), how);
    const moved = this.markedFields.map((f, i) => ({ ...f, ...place(to[i].l, to[i].t) }));
    if (moved.every((f, i) => left(f) === left(this.markedFields[i]) && top(f) === top(this.markedFields[i]))) return null;
    const all = this.draft.fields.map((f) => moved.find((m) => m.id === f.id) ?? f);
    return moved.some((f) => this.touching(f, f.cols, f.rows, all).length) ? null : moved;
  }

  align(how: Arrange) {
    for (const { id, x, dx, y, dy } of this.arranged(how) ?? []) Object.assign(this.draft?.fields.find((f) => f.id === id) ?? {}, { x, dx, y, dy });
  }

  slotAt = (f: BoardField, at: { col: number; row: number }) => f.slots.find((s) => s.col === at.col && s.row === at.row);

  take(f: BoardField, at: { col: number; row: number }) {
    f.slots = f.slots.filter((s) => s.col !== at.col || s.row !== at.row);
    this.unpick();
  }

  removeTile(f: BoardField, tile: Tile) {
    const n = tile.games.length;
    if (n > 1 && !confirm(t("Switcher mit {n} Spielen aus dem Feld nehmen?", { n }))) return;
    this.take(f, tile);
  }

  /** Tries sizes a field may grow to, starting with those that disturb least. */
  growing<T>(f: BoardField, attempt: (fits: (cols: number, rows: number) => boolean) => T | null): T | null {
    const inWindow = (cols: number) => cols === f.cols || colsW(cols) <= this.layout.maxW(left(f));
    return (
      attempt((cols, rows) => inWindow(cols) && !this.touching(f, cols, rows).length) ??
      // Nothing free around it: other fields move down.
      attempt((cols) => cols === f.cols) ??
      attempt(() => true)
    );
  }

  /** Gives a tile another size and returns it, or null if there is no room. */
  reshape(f: BoardField, slot: BoardSlot, format: Format, anchored = false): BoardSlot | null {
    const out = this.growing(f, (fits) => resizeIn(f, slot, format, fits, anchored));
    const tile = out?.slots.at(-1);
    if (!out || !tile) return null;
    Object.assign(f, out);
    this.makeRoom(f);
    return tile;
  }

  resizeTile(f: BoardField, at: { col: number; row: number }, size: TileSize) {
    const slot = this.slotAt(f, at);
    if (!slot || (slot.size ?? "normal") === size) return;
    const tile = this.reshape(f, slot, { size });
    if (!tile) return app.error(t("In diesem Feld ist kein Platz für diese Größe"));
    const open = this.listing;
    this.unpick();
    if (open) this.listing = { field: f.id, col: tile.col, row: tile.row };
  }

  isPicked = (f: BoardField, at: string) => this.picked?.field === f.id && this.picked.at.includes(at);

  /** Also closes the list: what they point at may have moved. */
  unpick() {
    this.picked = null;
    this.listing = null;
    this.marked = [];
  }

  pick(f: BoardField, at: string) {
    const now = this.picked?.field === f.id ? this.picked.at : [];
    const next = now.includes(at) ? now.filter((x) => x !== at) : [...now, at];
    this.marked = [];
    this.picked = next.length ? { field: f.id, at: next } : null;
  }

  /** Lists the games of a switcher; closes the picker for the field's style. */
  list(at: typeof this.listing) {
    this.listing = at;
    this.styling = null;
  }

  makeSwitcher() {
    const f = this.pickedField;
    if (!f || this.pickedGames < 2) return;
    const [first] = [...this.pickedTiles].sort((a, b) => a.row - b.row || a.col - b.col);
    f.slots = group(f, this.pickedTiles);
    this.unpick();
    // Offers the ways it can show its games.
    this.listing = { field: f.id, col: first.col, row: first.row };
  }

  /** Changes how a switcher shows its games, and its size if that does not
   * suit the new way. */
  setFlow(f: BoardField, slot: BoardSlot, flow: Flow) {
    if ((slot.flow ?? "single") === flow) return;
    const sizes = sizesFor(flow);
    if (sizes.some((s) => s.id === (slot.size ?? "normal"))) {
      slot.flow = flow;
      return;
    }
    const tile = this.reshape(f, slot, { size: sizes[0].id });
    if (!tile) return app.error(t("In diesem Feld ist kein Platz für diese Größe"));
    const placed = this.slotAt(f, tile);
    if (placed) placed.flow = flow;
    this.listing = { field: f.id, col: tile.col, row: tile.row };
  }

  /** Puts games of a switcher back into the field, each on its own. */
  takeOut(f: BoardField, slot: BoardSlot, games: number[]) {
    const out = this.growing(f, (fits) => release(f, slot, games, fits));
    if (!out) return app.error(t("In diesem Feld ist kein Platz für alle Spiele"));
    Object.assign(f, out);
    this.makeRoom(f);
  }

  split(f: BoardField, at: { col: number; row: number }) {
    const slot = this.slotAt(f, at);
    if (slot) this.takeOut(f, slot, gamesOf(slot).slice(1));
    this.unpick();
  }
}
