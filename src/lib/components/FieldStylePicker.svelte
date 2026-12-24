<script lang="ts">
  // Picks the style of a board's field; the field shows it at once.
  import { t } from "#lib/i18n.svelte.ts";
  import { FIELD_STYLES, type BoardField } from "#lib/types.ts";

  let { field, onall, onclose }: { field: BoardField; onall: () => void; onclose: () => void } = $props();

  let style = $derived(field.style ?? "standard");
  let popup: HTMLElement;

  function onPointer(e: PointerEvent) {
    // The button that opened it closes it itself.
    const el = e.target as HTMLElement;
    if (!popup.contains(el) && !el.closest("[aria-expanded=true]")) onclose();
  }
</script>

<svelte:window
  onpointerdown={onPointer}
  onkeydowncapture={(e) => {
    // Escape would leave the edit mode otherwise.
    if (e.key === "Escape") {
      e.stopPropagation();
      onclose();
    }
  }} />

<div class="popup" role="dialog" aria-label={t("Stil des Felds")} bind:this={popup}>
  <div class="styles" role="radiogroup" aria-label={t("Stil des Felds")}>
    {#each FIELD_STYLES as s (s.id)}
      <button role="radio" aria-checked={style === s.id} class:on={style === s.id} onclick={() => (field.style = s.id)}>
        <span class="sample"><span class="box {s.id}"><i></i><i></i></span></span>
        {t(s.label)}
      </button>
    {/each}
  </div>
  {#if style === "border"}
    <label><input type="radio" checked={!field.borderColor} onchange={() => (field.borderColor = null)} />{t("Farbe aus den Covern")}</label>
    <label>
      <input type="radio" checked={!!field.borderColor} onchange={() => (field.borderColor ??= "#8fa8ff")} />{t("Eigene Farbe")}
      <input type="color" aria-label={t("Eigene Farbe")} value={field.borderColor ?? "#8fa8ff"} oninput={(e) => (field.borderColor = e.currentTarget.value)} />
    </label>
  {/if}
  <button class="btn" onclick={onall}>{t("Für alle Felder übernehmen")}</button>
</div>

<style>
  .popup {
    position: absolute;
    top: 44px;
    right: 8px;
    z-index: 6;
    width: 300px;
    padding: 14px;
    border-radius: 14px;
    background: var(--surface-2);
    border: 1px solid var(--border-strong);
    box-shadow: 0 16px 40px rgb(0 0 0 / 0.55);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .styles {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  .styles button {
    padding: 8px;
    border-radius: 10px;
    border: 1px solid var(--border);
    background: none;
    font-size: 13px;
    display: flex;
    flex-direction: column;
    gap: 7px;
    align-items: center;
  }
  .styles button:hover {
    background: var(--surface-3);
  }
  .styles button.on {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
  }
  .sample {
    width: 100%;
    height: 48px;
    padding: 7px 14px;
    border-radius: 7px;
    background: linear-gradient(120deg, #1c6f74, #5a3fa8 60%, #9c3b6d);
  }
  .box {
    height: 100%;
    padding: 5px;
    border-radius: 6px;
    border: 1px solid transparent;
    display: flex;
    gap: 4px;
  }
  .box i {
    width: 14px;
    border-radius: 2px;
    background: #f2d7b8;
  }
  .box.standard {
    background: rgb(22 24 29 / 0.85);
  }
  .box.glass {
    background: rgb(255 255 255 / 0.2);
    border-color: rgb(255 255 255 / 0.3);
  }
  .box.border {
    background: rgb(22 24 29 / 0.7);
    border: 2px solid #ff9d5c;
  }
  label {
    display: flex;
    align-items: center;
    gap: 9px;
    font-size: 14px;
  }
  label input[type="radio"] {
    accent-color: var(--accent);
    margin: 0;
  }
  input[type="color"] {
    margin-left: auto;
    width: 44px;
    height: 28px;
    padding: 2px;
    border-radius: 8px;
    border: 1px solid var(--border-strong);
    background: none;
  }
</style>
