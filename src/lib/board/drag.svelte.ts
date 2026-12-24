// Dragging on a board that is being edited: fields, their corners, the corner
// of a band, and games between slots and the list.
import { guides, snapMove, type Line } from "../align";
import { dropSpot, replaceAt, span, swapInto, type Spot } from "../tiles";
import { MAX_FIELD_COLS, MAX_FIELD_ROWS, bandFormat, type BoardField } from "../types";
import type { BoardEditor } from "./editor.svelte";
import { CH, CW, GAP, STEP, auto, place, top, type Tile } from "./fields";
import type { BoardLayout } from "./layout.svelte";

export const SLOT_MIME = "application/x-board-slot";
const GAME_MIME = "application/x-game-id";

type Height = { rows: number; height: number | null };

export class BoardDrag {
  readonly #editor: BoardEditor;
  readonly #layout: BoardLayout;
  /** The game being dragged; its data can't be read before the drop. */
  dragged: { gameId: number; from: { field: string; col: number; row: number } | null } | null = null;
  /** Where it would land. */
  landing = $state<({ field: string } & Spot) | null>(null);
  /** What the dragged field is level with. */
  lines = $derived.by((): Line[] => {
    const f = this.#editor.draft?.fields.find((f) => f.id === this.#editor.dragging?.id);
    if (!this.#editor.draft || !f || !this.#editor.dragging || this.#editor.dragging.blocked || this.#editor.dragging.mode === "band") return [];
    if (this.#editor.dragging.mode === "move") return guides(this.#layout.rect(f), this.#editor.draft.fields.filter((o) => o !== f).map((o) => this.#layout.rect(o)));
    const row = this.#editor.draft.fields.filter((o) => this.#layout.bottom(o) === this.#layout.bottom(f)).map((o) => this.#layout.rect(o));
    if (row.length < 2 || !this.#layout.stretched(f)) return [];
    const l = Math.min(...row.map((r) => r.l));
    return [{ l, t: this.#layout.bottom(f), w: Math.max(...row.map((r) => r.r)) - l, h: 0 }];
  });

  constructor(editor: BoardEditor) {
    this.#editor = editor;
    this.#layout = editor.layout;
  }

  // ---- fields ----------------------------------------------------------------

  /** The height nearest to `wanted` px: that of whole rows, or one that ends
   * level with a field beside it. `now` stays possible in any case. */
  snapHeight(f: BoardField, wanted: number, minRows: number, now: Height): Height {
    const px = (h: Height) => this.#layout.fieldH({ ...f, ...h });
    const whole: Height[] = [];
    for (let rows = minRows; rows <= MAX_FIELD_ROWS; rows++) whole.push({ rows, height: null });
    const own = this.#layout.rect(f);
    const edges = (this.#editor.draft?.fields ?? []).flatMap((o): Height[] => {
      const r = this.#layout.rect(o);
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

  /** Drag a field by its handle (move) or its corner (resize), snapping to
   * other fields and the grid. It may pass over other fields; it glows red while it would
   * overlap one, and snaps back if let go there. */
  startDrag(e: PointerEvent, f: BoardField, mode: "move" | "resize") {
    if (!this.#editor.draft || e.button !== 0) return;
    e.preventDefault();
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    const start = { px: e.clientX, py: e.clientY, at: this.#layout.rect(f), cols: f.cols, rows: f.rows, height: f.height ?? null };
    // Shrinking never cuts off a placed game.
    const minCols = Math.max(1, ...f.slots.map((s) => s.col + span(s).cols));
    const minRows = Math.max(1, ...f.slots.map((s) => s.row + span(s).rows));
    this.#editor.wasDrag = false;
    this.#editor.dragging = { id: f.id, mode, blocked: false };
    const move = (ev: PointerEvent) => {
      const dx = ev.clientX - start.px;
      const dy = ev.clientY - start.py;
      if (mode === "move") {
        // A click does not move it.
        if (!this.#editor.wasDrag && Math.hypot(dx, dy) < 4) return;
        this.#editor.wasDrag = true;
        const { l, t, r, b } = start.at;
        const others = (this.#editor.draft?.fields ?? []).filter((o) => o.id !== f.id).map((o) => this.#layout.rect(o));
        const to = snapMove({ l: l + dx, t: t + dy, r: r + dx, b: b + dy }, others, STEP);
        Object.assign(f, place(to.l, to.t));
      } else {
        f.cols = Math.min(MAX_FIELD_COLS, Math.max(minCols, start.cols + Math.round(dx / (CW + GAP))));
        Object.assign(f, this.snapHeight(f, start.at.b - start.at.t + dy, minRows, { rows: start.rows, height: start.height }));
      }
      this.#editor.dragging = { id: f.id, mode, blocked: this.#editor.touching(f).length > 0 };
    };
    const up = () => {
      if (this.#editor.dragging?.blocked) {
        Object.assign(f, place(start.at.l, start.at.t));
        f.cols = start.cols;
        f.rows = start.rows;
        f.height = start.height;
      }
      this.#editor.dragging = null;
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
      el.removeEventListener("pointercancel", up);
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", up);
  }

  /** Pulls a band to another length by its corner, in whole slots. Each step
   * starts from how the board was before, so pulling back undoes it all. */
  pullBand(e: PointerEvent, f: BoardField, tile: Tile) {
    if (!this.#editor.draft || e.button !== 0) return;
    e.preventDefault();
    this.#editor.unpick();
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    const flow = tile.flow ?? "single";
    const before = $state.snapshot(this.#editor.draft.fields);
    const own = span(tile);
    const step = { x: CW + GAP, y: this.#layout.slotH(f) + GAP };
    const least = { cols: flow === "horizontal" ? 2 : 1, rows: flow === "vertical" ? 2 : 1 };
    let now = own;
    this.#editor.dragging = { id: f.id, mode: "band", blocked: false };
    const pull = (to: typeof now) => {
      for (const o of this.#editor.draft?.fields ?? []) Object.assign(o, structuredClone(before.find((b) => b.id === o.id)));
      if (to.cols === own.cols && to.rows === own.rows) return true;
      const slot = this.#editor.slotAt(f, tile);
      return !!slot && !!this.#editor.reshape(f, slot, bandFormat(flow, to.cols, to.rows), true);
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
      this.#editor.dragging = null;
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
      el.removeEventListener("pointercancel", up);
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", up);
  }

  dragGame(e: DragEvent, gameId: number, from: typeof this.landing = null) {
    this.dragged = { gameId, from: from && { field: from.field, col: from.col, row: from.row } };
    e.dataTransfer?.setData(GAME_MIME, String(gameId));
    if (from) e.dataTransfer?.setData(SLOT_MIME, "1");
    if (e.dataTransfer) e.dataTransfer.effectAllowed = "copyMove";
  }

  dragEnd() {
    this.dragged = null;
    this.landing = null;
  }

  /** What dropping the dragged game on a slot does: where it lands and the
   * fields' slots after that. Null if there is no room for it. */
  planDrop(f: BoardField, col: number, row: number) {
    if (!this.#editor.draft || !this.dragged || auto(f)) return null;
    const { gameId, from } = this.dragged;
    const srcField = from && this.#editor.draft.fields.find((x) => x.id === from.field);
    const src = from && srcField ? this.#editor.slotAt(srcField, from) : undefined;
    const spot = dropSpot(f, col, row, src ?? {}, src);
    if (!spot) return null;
    const result = src && srcField ? swapInto(srcField, src, f, spot) : replaceAt(f, gameId, spot);
    return result && { ...result, landing: { field: f.id, ...result.landing } };
  }

  onSlotOver(e: DragEvent, f: BoardField, col: number, row: number) {
    const plan = this.planDrop(f, col, row);
    this.landing = plan?.landing ?? null;
    if (plan) e.preventDefault();
  }

  onSlotDrop(e: DragEvent, f: BoardField, col: number, row: number) {
    e.preventDefault();
    const plan = this.planDrop(f, col, row);
    for (const [field, slots] of plan?.slots ?? []) field.slots = slots;
    this.#editor.unpick();
    this.dragEnd();
  }

  dropOnPool(e: DragEvent) {
    e.preventDefault();
    const from = this.dragged?.from;
    const src = from && this.#editor.draft?.fields.find((x) => x.id === from.field);
    if (src) this.#editor.take(src, from);
    this.dragEnd();
  }
}
