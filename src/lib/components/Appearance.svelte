<script lang="ts">
  import { t } from "#lib/i18n.svelte.ts";
  import { accentVars, appearance, hexToRgb, THEMES } from "#lib/theme.svelte.ts";
  import Icon from "./Icon.svelte";

  let shownAccent = $derived(accentVars(hexToRgb(appearance.accent)!, appearance.theme)["--accent"]);
  /** The picked colour would be hard to read and is shown differently. */
  let adjusted = $derived(shownAccent !== appearance.accent.toLowerCase());
  let changed = $derived(appearance.id !== "standard" || appearance.own !== null || appearance.fromCover);
</script>

<section class="panel" aria-labelledby="appearance">
  <h2 id="appearance">{t("Darstellung")}</h2>
  <div class="themes" role="radiogroup" aria-label={t("Thema")}>
    {#each THEMES as theme (theme.id)}
      {@const on = theme.id === appearance.id}
      <button class="theme" class:on role="radio" aria-checked={on} onclick={() => appearance.pick(theme.id)}>
        <span
          class="mini"
          aria-hidden="true"
          style="--m-bg: {theme.bg}; --m-side: {theme.bgRaised}; --m-surface: {theme.surface2}; --m-line: {theme.borderStrong}; --m-accent: {theme.accent}">
          <span class="side"><i class="logo"></i><i></i><i></i><i></i></span>
          <span class="page"><i class="stage"><i class="play"></i></i><span class="covers"><i></i><i></i><i></i><i></i></span></span>
        </span>
        <span>{t(theme.label)}</span>
      </button>
    {/each}
  </div>
  <div class="row">
    <label class="colour">
      <input
        type="color"
        value={shownAccent}
        oninput={(e) => appearance.tryAccent(e.currentTarget.value)}
        onchange={(e) => {
          appearance.tryAccent(e.currentTarget.value);
          appearance.save();
        }} />
      <span>{t("Eigene Akzentfarbe")}</span>
    </label>
    {#if appearance.own !== null}
      <button class="btn" onclick={() => appearance.pick(appearance.id)}>{t("Farbe des Themas")}</button>
    {/if}
    <span class="spacer"></span>
    <button class="btn" onclick={() => appearance.reset()} disabled={!changed}><Icon name="undo" size={16} />{t("Zurücksetzen")}</button>
  </div>
  {#if appearance.own !== null && adjusted}
    <p class="muted small">{t("Die Farbe wurde etwas angepasst, damit Text und Knöpfe lesbar bleiben.")}</p>
  {/if}
  <label class="check">
    <input type="checkbox" bind:checked={appearance.fromCover} onchange={() => appearance.save()} />
    <span>{t("Farbe vom Cover")}</span>
  </label>
  <p class="muted small indent">{t("Auf der Bühne über „Alle Spiele“ und in den Spieldetails richtet sich die Akzentfarbe nach dem gezeigten Spiel.")}</p>
</section>

<style>
  .panel {
    padding: 28px 32px;
    border-radius: 20px;
    background: var(--surface);
    border: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 18px;
  }
  h2 {
    font-size: 21px;
    font-weight: 600;
  }
  .themes {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(128px, 1fr));
    gap: 14px;
  }
  .theme {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 0;
    border: 0;
    border-radius: 12px;
    background: none;
    color: var(--text-2);
    font-size: 14px;
    text-align: left;
  }
  .theme.on {
    color: var(--text);
    font-weight: 600;
  }
  .mini {
    display: flex;
    height: 88px;
    border-radius: 12px;
    overflow: hidden;
    background: var(--m-bg);
    border: 1px solid var(--m-line);
    outline: 2px solid transparent;
    outline-offset: 2px;
  }
  .theme:hover .mini {
    outline-color: var(--border-strong);
  }
  .theme.on .mini {
    outline-color: var(--accent);
  }
  .mini i {
    display: block;
  }
  .side {
    display: flex;
    flex-direction: column;
    gap: 6px;
    width: 28%;
    padding: 9px 7px;
    background: var(--m-side);
    border-right: 1px solid var(--m-line);
  }
  .side i {
    height: 4px;
    border-radius: 2px;
    background: var(--m-line);
  }
  .side .logo {
    width: 11px;
    height: 11px;
    border-radius: 3px;
    margin-bottom: 3px;
    background: var(--m-accent);
  }
  .page {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 7px;
    padding: 9px;
  }
  .page .stage {
    position: relative;
    height: 32px;
    border-radius: 5px;
    background: var(--m-surface);
  }
  .page .play {
    position: absolute;
    right: 5px;
    bottom: 5px;
    width: 22px;
    height: 9px;
    border-radius: 3px;
    background: var(--m-accent);
  }
  .covers {
    flex: 1;
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 5px;
  }
  .covers i {
    border-radius: 3px;
    background: var(--m-surface);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }
  .spacer {
    flex: 1;
  }
  label {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 14px;
    cursor: pointer;
  }
  input[type="color"] {
    width: 44px;
    height: 32px;
    padding: 2px;
    border: 1px solid var(--border-strong);
    border-radius: 8px;
    background: none;
    cursor: pointer;
  }
  p {
    margin: 0;
    line-height: 1.55;
  }
  .small {
    font-size: 13px;
  }
  .indent {
    margin: -4px 0 0 30px;
  }
</style>
