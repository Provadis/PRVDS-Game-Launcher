/**
 * Whether the user can be looking at the window. Nothing may animate by
 * itself otherwise. A covered or hidden window has no focus either, and
 * unlike the visibility that is reported reliably in all cases.
 */
class Attention {
  here = $state(document.visibilityState === "visible" && document.hasFocus());

  constructor() {
    const update = () => (this.here = document.visibilityState === "visible" && document.hasFocus());
    window.addEventListener("focus", update);
    window.addEventListener("blur", update);
    document.addEventListener("visibilitychange", update);
  }
}

export const attention = new Attention();
