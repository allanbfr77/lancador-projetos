<script lang="ts">
  import { tick } from 'svelte';
  import type { Project } from './api';
  import Icon from './Icon.svelte';
  import { launch, metaOf, runScript, saveMeta } from './store.svelte';

  let { project: p, anchor, onclose }: { project: Project; anchor: HTMLElement; onclose: () => void } = $props();

  type Item = { name: string; label: string; command: string; source?: string; dir?: string; custom?: boolean };

  const meta = $derived(metaOf(p.path));
  let filter = $state('');
  let input = $state<HTMLInputElement>();
  let panel = $state<HTMLDivElement>();
  let pos = $state({ left: 0, top: 0, maxH: 400 });

  /** Grupos: raiz, cada subpasta e comandos próprios. */
  const groups = $derived.by(() => {
    const q = filter.trim().toLowerCase();
    const match = (i: Item) => !q || i.label.toLowerCase().includes(q) || i.command.toLowerCase().includes(q);
    const out: { title: string; items: Item[] }[] = [];
    const root = p.scripts.filter((s) => !s.dir).map((s) => ({ ...s, label: s.name }));
    if (root.length) out.push({ title: p.parts?.length ? 'Raiz' : 'Scripts', items: root.filter(match) });
    for (const part of p.parts ?? []) {
      const items = p.scripts
        .filter((s) => s.dir === part.path)
        .map((s) => ({ ...s, label: s.name.slice(part.name.length + 3) }));
      out.push({ title: part.name, items: items.filter(match) });
    }
    const custom = (meta.commands ?? []).map((c) => ({ name: c.name, label: c.name, command: c.cmd, custom: true }));
    if (custom.length) out.push({ title: 'Comandos próprios', items: custom.filter(match) });
    return out.filter((g) => g.items.length);
  });
  const total = $derived(p.scripts.length + (meta.commands?.length ?? 0));

  $effect(() => {
    // Posição fixa junto ao botão; abre para cima se não couber embaixo.
    const r = anchor.getBoundingClientRect();
    const w = 320;
    const below = window.innerHeight - r.bottom - 12;
    const above = r.top - 12;
    const up = below < 260 && above > below;
    const maxH = Math.min(440, up ? above : below);
    pos = {
      left: Math.max(8, Math.min(r.left, window.innerWidth - w - 8)),
      top: up ? r.top - 6 - maxH : r.bottom + 6,
      maxH,
    };
    tick().then(() => input?.focus());
  });

  function run(i: Item) {
    onclose();
    if (i.custom) launch(p, i.command, i.name);
    else runScript(p, i);
  }
  function pin(i: Item, e: MouseEvent) {
    e.stopPropagation();
    saveMeta(p.path, { main: meta.main === i.name ? undefined : i.name });
  }
  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape') onclose();
    if (e.key === 'Enter') {
      const first = groups[0]?.items[0];
      if (first) run(first);
    }
  }
</script>

<svelte:window onresize={onclose} />

<button class="scrim" aria-label="Fechar" onclick={onclose}></button>
<div class="panel" bind:this={panel} style={`left:${pos.left}px; top:${pos.top}px; max-height:${pos.maxH}px`} role="menu">
  {#if total > 8}
    <div class="search">
      <Icon name="search" size={13} />
      <input bind:this={input} bind:value={filter} onkeydown={onKey} placeholder="Filtrar scripts…" spellcheck="false" />
    </div>
  {:else}
    <input class="sr" bind:this={input} onkeydown={onKey} aria-label="Scripts" />
  {/if}
  <div class="list">
    {#each groups as g (g.title)}
      <div class="group">{g.title}</div>
      {#each g.items as i (g.title + i.name)}
        <div class="item" role="menuitem" tabindex="-1" onclick={() => run(i)} onkeydown={() => {}}>
          <Icon name={i.source === 'browser' ? 'globe' : 'play'} size={10} />
          <span class="name">{i.label}</span>
          <span class="cmd mono">{i.source === 'browser' ? 'navegador' : i.command}</span>
          {#if !i.custom}
            <button class="pin" class:on={meta.main === i.name} title={meta.main === i.name ? 'Deixar de ser o botão principal' : 'Usar como botão principal do cartão'} onclick={(e) => pin(i, e)}>
              <Icon name="star" size={11} fill={meta.main === i.name} />
            </button>
          {/if}
        </div>
      {/each}
    {:else}
      <div class="none">Nenhum script{filter ? ` com “${filter}”` : ''}.</div>
    {/each}
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 40;
    cursor: default;
  }
  .panel {
    position: fixed;
    z-index: 41;
    width: 320px;
    display: flex;
    flex-direction: column;
    background: var(--raise);
    border: 1px solid var(--line);
    border-radius: 10px;
    box-shadow: 0 18px 50px rgba(0, 0, 0, 0.55);
    overflow: hidden;
  }
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 10px;
    height: 38px;
    border-bottom: 1px solid var(--line);
    color: var(--faint);
    flex: none;
  }
  .search input {
    flex: 1;
    border: 0;
    outline: 0;
    background: transparent;
  }
  .sr {
    position: absolute;
    opacity: 0;
    width: 1px;
    height: 1px;
    pointer-events: none;
  }
  .list {
    overflow-y: auto;
    padding: 4px;
  }
  .group {
    padding: 8px 8px 4px;
    font-size: 10.5px;
    font-weight: 600;
    letter-spacing: 0.07em;
    text-transform: uppercase;
    color: var(--faint);
  }
  .item {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 8px;
    border-radius: 6px;
    cursor: pointer;
    min-width: 0;
  }
  .item :global(svg) {
    color: var(--faint);
    flex: none;
  }
  .item:hover {
    background: var(--line);
  }
  .item:hover > :global(svg) {
    color: var(--accent);
  }
  .name {
    font-family: var(--mono);
    font-size: 12.5px;
    white-space: nowrap;
  }
  .cmd {
    flex: 1;
    min-width: 0;
    font-size: 11px;
    color: var(--faint);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    text-align: right;
  }
  .pin {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 5px;
    opacity: 0;
    color: var(--faint);
  }
  .item:hover .pin,
  .pin.on {
    opacity: 1;
  }
  .pin.on,
  .pin:hover {
    color: var(--accent);
  }
  .none {
    padding: 14px;
    color: var(--muted);
    text-align: center;
  }
</style>
