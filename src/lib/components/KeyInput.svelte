<script lang="ts">
  import { t } from "#lib/i18n.svelte.ts";

  interface Props {
    label: string;
    /** There is a key already. It is never shown, only replaced or removed. */
    stored: boolean;
    /** Null: no change. Empty: the stored key goes. */
    value: string | null;
    placeholder?: string;
  }
  let { label, stored, value = $bindable(), placeholder = "" }: Props = $props();

  let removing = $derived(stored && value === "");
</script>

<div class="key">
  <label>
    <span>{label}</span>
    <input
      class="input"
      type="password"
      autocomplete="off"
      value={value ?? ""}
      oninput={(e) => (value = e.currentTarget.value.trim() || null)}
      placeholder={removing ? t("Wird beim Speichern entfernt") : stored ? t("Gespeichert. Zum Ersetzen neu eingeben.") : placeholder}
    />
  </label>
  {#if stored}
    <button class="btn" type="button" onclick={() => (value = removing ? null : "")} aria-label={t(removing ? "{label} behalten" : "{label} entfernen", { label })}>
      {removing ? t("Behalten") : t("Entfernen")}
    </button>
  {/if}
</div>

<style>
  .key {
    display: flex;
    align-items: flex-end;
    gap: 10px;
  }
  label {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    font-size: 14px;
    color: var(--text-2);
  }
</style>
