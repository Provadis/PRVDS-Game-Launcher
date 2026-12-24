// Everything behind a board on the screen, for the components that draw it.
import { BoardColours } from "./colours.svelte";
import { BoardDrag } from "./drag.svelte";
import { BoardEditor } from "./editor.svelte";
import type { BoardLayout } from "./layout.svelte";
import { Spotlight } from "./spotlight.svelte";

export class BoardScreen {
  readonly editor: BoardEditor;
  readonly layout: BoardLayout;
  readonly drag: BoardDrag;
  readonly spotlight: Spotlight;
  readonly colours: BoardColours;

  /** While a component starts, as it adds effects to it. */
  constructor(id: () => number) {
    this.editor = new BoardEditor(id);
    this.layout = this.editor.layout;
    this.drag = new BoardDrag(this.editor);
    this.spotlight = new Spotlight(this.editor);
    this.colours = new BoardColours(() => this.editor.shown);
  }
}
