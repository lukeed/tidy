<script lang="ts">
  import { tick } from "svelte";
  import type { Snippet } from "svelte";
  import { fly } from "svelte/transition";

  type Option = { value: string; label: string; disabled?: boolean; group?: string };

  let { options, value = $bindable(), placeholder = "Search…", multiple = false, item, empty, onchange }: {
    options: Option[]; value?: string | string[]; placeholder?: string; multiple?: boolean;
    item?: Snippet<[Option, boolean]>; empty?: Snippet<[string]>; onchange?: (value: string | string[]) => void
  } = $props();

  let query = $state("");
  let open = $state(false);
  let active = $state(0);
  let input: HTMLInputElement | undefined = $state();
  let list: HTMLUListElement | undefined = $state();

  let matches = $derived(options.filter((o) => o.label.toLowerCase().includes(query.trim().toLowerCase())));
  let groups = $derived(Object.entries(Object.groupBy(matches, (o) => o.group ?? "")) as [string, Option[]][]);
  let selected = $derived(new Set(Array.isArray(value) ? value : value ? [value] : []));

  $effect(() => {
    if (active >= matches.length) active = Math.max(0, matches.length - 1);
  });

  async function choose(option: Option) {
    if (option.disabled) return;
    if (multiple) {
      let next = new Set(selected);
      next.has(option.value) ? next.delete(option.value) : next.add(option.value);
      value = [...next];
    } else {
      value = option.value; query = option.label; open = false;
    }
    onchange?.(value!);
    await tick();
    list?.querySelector<HTMLElement>(`[data-index="${active}"]`)?.scrollIntoView({ block: "nearest" });
  }

  function onkeydown(event: KeyboardEvent) {
    switch (event.key) {
      case "ArrowDown": event.preventDefault(); open = true; active = (active + 1) % matches.length; break;
      case "ArrowUp": event.preventDefault(); active = (active - 1 + matches.length) % matches.length; break;
      case "Enter": if (open && matches[active]) { event.preventDefault(); choose(matches[active]); } break;
      case "Escape": open = false; input?.blur(); break;
    }
  }
</script>

<div class="combobox" class:open role="combobox" aria-expanded={open} aria-haspopup="listbox" aria-controls="combobox-list">
  {#if multiple && selected.size}
    <ul class="chips">
      {#each [...selected] as chosen (chosen)}
        {@const option = options.find((o) => o.value === chosen)}
        <li>{option?.label ?? chosen}<button type="button" aria-label="Remove {option?.label}" onclick={() => option && choose(option)}>×</button></li>
      {/each}
    </ul>
  {/if}
  <input bind:this={input} bind:value={query} {placeholder} onfocus={() => (open = true)} onblur={() => setTimeout(() => (open = false), 120)} {onkeydown} aria-autocomplete="list" aria-activedescendant={open ? `option-${active}` : undefined} />
  {#if open}
    <ul id="combobox-list" role="listbox" bind:this={list} transition:fly={{ y: -4, duration: 120 }} aria-multiselectable={multiple}>
      {#each groups as [group, entries], g (group)}
        {#if group}<li class="group" role="presentation">{group}</li>{/if}
        {#each entries as option, i (option.value)}
          {@const index = matches.indexOf(option)}
          <li id="option-{index}" data-index={index} role="option" aria-selected={selected.has(option.value)} aria-disabled={option.disabled} class:active={index === active} onmousedown={(e) => { e.preventDefault(); choose(option); }} onmouseenter={() => (active = index)}>
            {#if item}{@render item(option, selected.has(option.value))}{:else}{option.label}{/if}
          </li>
        {/each}
      {:else}
        <li class="empty">{#if empty}{@render empty(query)}{:else}No results for “{query}”{/if}</li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .combobox { position: relative; display: grid; gap: .25rem }
  [role="listbox"] { position: absolute; inset: 100% 0 auto; max-height: 16rem; overflow: auto; background: var(--surface, white); border: 1px solid var(--border); border-radius: .5rem; box-shadow: 0 8px 24px rgb(0 0 0 / .12); }
  [role="option"].active { background: var(--accent-soft) }
  [aria-disabled="true"] { opacity: .5; pointer-events: none }
  .chips { display: flex; flex-wrap: wrap; gap: .25rem; li { display: inline-flex; gap: .25rem; padding: 0 .5rem; border-radius: 999px; background: var(--accent-soft) } }
  .group { font-size: .75rem; text-transform: uppercase; color: var(--muted) }
</style>
