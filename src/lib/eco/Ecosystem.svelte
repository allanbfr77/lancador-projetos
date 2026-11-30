<script lang="ts">
  // Aba Ecossistema: mapa vivo dos projetos, suas conexões, saúde e impacto.
  import { onMount } from 'svelte';
  import type { Analysis, Link } from '../api';
  import { invoke, openUrl } from '../api';
  import Icon from '../Icon.svelte';
  import { app, call, keyOf, launch, metaOf } from '../store.svelte';
  import Graph, { type Selection } from './Graph.svelte';
  import LinkEditor from './LinkEditor.svelte';
  import {
    buildGraph,
    categoryLabel,
    confidenceLabel,
    FLOW,
    insights,
    kindLabel,
    reach,
    rootOf,
    searchNodes,
    type Confidence,
    type EdgeKind,
    type GEdge,
    type GNode,
  } from './model';

  let { query = '' }: { query?: string } = $props();

  // ---------- Filtros (lembrados entre sessões) ----------
  type Filters = {
    conf: Record<Confidence | 'rejected', boolean>;
    kinds: Record<EdgeKind, boolean>;
    resources: 'shared' | 'all' | 'none';
    independents: boolean;
    onlyRunning: boolean;
    group: string;
    depth: number;
    side: boolean;
    legend: boolean;
  };
  const DEFAULT: Filters = {
    conf: { confirmed: true, probable: true, hypothesis: true, rejected: false },
    kinds: { dependency: true, network: true, resource: true, manual: true, profile: true, part: true, mention: true },
    resources: 'shared',
    independents: true,
    onlyRunning: false,
    group: '',
    depth: 0,
    side: true,
    legend: true,
  };
  function loadFilters(): Filters {
    try {
      const s = JSON.parse(localStorage.getItem('eco-filters-v1') || '{}');
      return { ...DEFAULT, ...s, conf: { ...DEFAULT.conf, ...s.conf }, kinds: { ...DEFAULT.kinds, ...s.kinds } };
    } catch {
      return structuredClone(DEFAULT);
    }
  }
  let f = $state(loadFilters());
  $effect(() => {
    const snap = JSON.stringify($state.snapshot(f));
    try {
      localStorage.setItem('eco-filters-v1', snap);
    } catch {
      /* sem armazenamento */
    }
  });
  let filtersOpen = $state(false);

  // ---------- Análise ----------
  let analysis = $state<Analysis | null>(null);
  let analyzing = $state(false);
  let failed = $state('');
  let now = $state(Date.now());

  async function analyze(force: boolean) {
    if (analyzing) return;
    analyzing = true;
    try {
      analysis = await invoke<Analysis>('ecosystem_analyze', { force });
      failed = '';
    } catch (e) {
      failed = String(e);
    } finally {
      analyzing = false;
    }
  }

  const pathsSig = $derived(app.projects.map((p) => `${p.path}|${p.exists}`).join(';'));
  let lastSig = '';
  $effect(() => {
    const sig = pathsSig;
    if (!app.loaded || sig === lastSig) return;
    lastSig = sig;
    analyze(false);
  });

  onMount(() => {
    // Atualização contínua: relê os arquivos a cada 90 s com a janela em uso.
    const t = setInterval(() => {
      now = Date.now();
      if (document.visibilityState === 'visible' && document.hasFocus() && analysis && Date.now() / 1000 - analysis.at > 90) analyze(true);
    }, 15000);
    const onFocus = () => {
      now = Date.now();
      if (analysis && Date.now() / 1000 - analysis.at > 90) analyze(true);
    };
    window.addEventListener('focus', onFocus);
    reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    return () => {
      clearInterval(t);
      window.removeEventListener('focus', onFocus);
    };
  });
  let reduced = $state(false);

  // ---------- Grafo ----------
  const graph = $derived(
    buildGraph({
      projects: app.projects,
      analysis,
      running: app.running,
      git: app.git,
      config: app.config,
      keyOf,
      metaGroup: (p) => metaOf(p).group,
    }),
  );
  const groups = $derived([...new Set(graph.nodes.map((n) => n.group).filter((g): g is string => !!g))].sort());

  let selected = $state<Selection>(null);
  const selNode = $derived(selected?.type === 'node' ? graph.byId.get(selected.id) : undefined);
  const selEdge = $derived(selected?.type === 'edge' ? graph.edges.find((e) => e.id === selected!.id) : undefined);
  $effect(() => {
    // Selecionado sumiu (projeto removido, conexão descartada e oculta).
    if (selected && !selNode && !selEdge) selected = null;
  });

  /** Conexões que passam pelos filtros de tipo e confiança. */
  const baseEdges = $derived(
    graph.edges.filter((e) => f.kinds[e.kind] && (e.review === 'rejected' ? f.conf.rejected : f.conf[e.confidence])),
  );
  const view = $derived.by(() => {
    const users = new Map<string, Set<string>>();
    for (const e of baseEdges) {
      if (e.review === 'rejected') continue;
      const t = graph.byId.get(e.to)!;
      if (t.type === 'resource') (users.get(t.id) ?? users.set(t.id, new Set()).get(t.id)!).add(rootOf(graph.byId.get(e.from)!));
    }
    const keep = new Set<string>();
    for (const n of graph.nodes) {
      if (n.type === 'resource') {
        const u = users.get(n.id)?.size ?? 0;
        if (u === 0) continue;
        if (f.resources === 'none' || (f.resources === 'shared' && u < 2 && selected?.id !== n.id)) continue;
      } else {
        if (f.group && n.group !== f.group) continue;
        if (f.onlyRunning && !n.running) continue;
      }
      keep.add(n.id);
    }
    let edges = baseEdges.filter((e) => keep.has(e.from) && keep.has(e.to));
    if (!f.independents) {
      const linked = new Set<string>();
      for (const e of edges) if (FLOW.includes(e.kind) && e.review !== 'rejected') {
        linked.add(rootOf(graph.byId.get(e.from)!));
        linked.add(rootOf(graph.byId.get(e.to)!));
      }
      for (const id of [...keep]) {
        const n = graph.byId.get(id)!;
        if (n.type !== 'resource' && !linked.has(rootOf(n))) keep.delete(id);
      }
    }
    // Filtro de grupo/rodando: recursos só ficam se ligados a quem ficou.
    if (f.group || f.onlyRunning || !f.independents) {
      const used = new Set<string>();
      for (const e of edges) if (keep.has(e.from) && graph.byId.get(e.from)!.type !== 'resource') used.add(e.to);
      for (const id of [...keep]) if (graph.byId.get(id)!.type === 'resource' && !used.has(id)) keep.delete(id);
    }
    // Foco: só a vizinhança do selecionado.
    if (f.depth > 0 && selNode && keep.has(selNode.id)) {
      const adj = new Map<string, string[]>();
      for (const e of edges) {
        (adj.get(e.from) ?? adj.set(e.from, []).get(e.from)!).push(e.to);
        (adj.get(e.to) ?? adj.set(e.to, []).get(e.to)!).push(e.from);
      }
      const near = new Set([selNode.id]);
      let frontier = [selNode.id];
      for (let d = 0; d < f.depth; d++) {
        const next: string[] = [];
        for (const x of frontier) for (const y of adj.get(x) ?? []) if (!near.has(y)) {
          near.add(y);
          next.push(y);
        }
        frontier = next;
      }
      for (const id of [...keep]) if (!near.has(id)) keep.delete(id);
    }
    edges = edges.filter((e) => keep.has(e.from) && keep.has(e.to));
    return { nodes: graph.nodes.filter((n) => keep.has(n.id)), edges };
  });

  /** Destaque: selecionado, conexões diretas (1) e indiretas (2+). */
  const highlight = $derived.by(() => {
    if (selEdge) {
      return { levels: new Map([[selEdge.from, 1], [selEdge.to, 1]]), edges: new Map([[selEdge.id, 0]]) };
    }
    if (!selNode) return { levels: null, edges: null };
    const r = reach(view.edges, selNode.id);
    const levels = new Map<string, number>([[selNode.id, 0]]);
    for (const [k, d] of r.down) levels.set(k, d);
    for (const [k, d] of r.up) levels.set(k, Math.min(levels.get(k) ?? d, d));
    const edges = new Map<string, number>();
    for (const e of view.edges) {
      if (e.from === selNode.id || e.to === selNode.id) {
        edges.set(e.id, 1);
        levels.set(e.from === selNode.id ? e.to : e.from, Math.min(levels.get(e.from === selNode.id ? e.to : e.from) ?? 1, 1));
        continue;
      }
      if (!FLOW.includes(e.kind) || e.review === 'rejected') continue;
      const downPath = (e.from === selNode.id || r.down.has(e.from)) && r.down.has(e.to);
      const upPath = (e.to === selNode.id || r.up.has(e.to)) && r.up.has(e.from);
      if (downPath || upPath) edges.set(e.id, 2);
    }
    return { levels, edges };
  });

  const matches = $derived(searchNodes(view.nodes, query));
  const matchSet = $derived(new Set(matches.map((n) => n.id)));

  let graphEl = $state<ReturnType<typeof Graph>>();
  export function searchEnter() {
    const n = matches[0];
    if (!n) return;
    selected = { type: 'node', id: n.id };
    graphEl?.focus(n.id);
  }
  function select(id: string) {
    selected = { type: 'node', id };
    graphEl?.focus(id);
  }

  // ---------- Inteligência ----------
  const insightEdges = $derived(graph.edges.filter((e) => e.review !== 'rejected' && f.conf[e.confidence]));
  const intel = $derived(insights(graph, insightEdges));

  const nodeEdges = $derived.by(() => {
    if (!selNode) return null;
    const all = graph.edges.filter((e) => (e.from === selNode.id || e.to === selNode.id) && (e.review !== 'rejected' || f.conf.rejected));
    const r = reach(insightEdges, selNode.id);
    const name = (id: string) => graph.byId.get(id)!;
    const roots = (m: Map<string, number>) =>
      [...m.entries()].filter(([, d]) => d > 1).map(([id, d]) => ({ node: name(id), d })).sort((a, b) => a.d - b.d || a.node.label.localeCompare(b.node.label));
    return {
      uses: all.filter((e) => e.directed && e.from === selNode.id),
      usedBy: all.filter((e) => e.directed && e.to === selNode.id),
      related: all.filter((e) => !e.directed),
      indirectUp: roots(r.up),
      indirectDown: roots(r.down),
      impact: new Set([...r.up.keys()].map((k) => rootOf(name(k))).filter((k) => k !== rootOf(selNode))).size,
    };
  });

  // ---------- Ações ----------
  let editing = $state<Partial<Link> | null>(null);
  async function review(e: GEdge, verdict: 'confirmed' | 'rejected' | null) {
    await call('review_link', { id: e.id, verdict }, verdict === 'confirmed' ? 'Conexão confirmada.' : verdict === 'rejected' ? 'Conexão descartada.' : 'Revisão desfeita.');
  }
  function editManual(e: GEdge) {
    const l = app.config?.links?.find((x) => x.id === e.manualId);
    if (l) editing = { ...l };
  }
  function openTerminal(n: GNode) {
    if (!n.project) return;
    launch(n.project, undefined, undefined, n.type === 'part' ? n.path : undefined);
  }

  const ago = (at: number) => {
    const s = Math.max(0, Math.round(now / 1000 - at));
    return s < 60 ? 'agora' : s < 3600 ? `há ${Math.round(s / 60)} min` : `há ${Math.round(s / 3600)} h`;
  };
  const other = (e: GEdge, id: string) => graph.byId.get(e.from === id ? e.to : e.from)!;
  const dotColor = (n: GNode) =>
    n.type === 'resource'
      ? ({ database: '#5aa9e6', ai: '#b48cf2', messaging: '#4fc1c6', hosting: '#8fa3bf', payments: '#7cc77a', lan: '#c9a27a', unknown: '#6b6e76' } as Record<string, string>)[n.category ?? ''] ?? '#9aa4b2'
      : ({ live: '#5fbf8a', ok: '#e6b23e', warn: '#f08c3a', missing: '#6b6e76' } as Record<string, string>)[n.health];

  function onKey(e: KeyboardEvent) {
    if (editing) return;
    const typing = (e.target as HTMLElement).closest('input, textarea, select');
    if (typing) return;
    if (e.key === 'Escape') selected = null;
    else if (e.key === 'f' || e.key === 'F') graphEl?.fit();
    else if (e.key === '+' || e.key === '=') graphEl?.zoom(1.25);
    else if (e.key === '-') graphEl?.zoom(0.8);
    else return;
    e.preventDefault();
  }
  const activeFilters = $derived(
    (Object.values(f.kinds).filter((v) => !v).length) +
      (['confirmed', 'probable', 'hypothesis'] as const).filter((c) => !f.conf[c]).length +
      (f.conf.rejected ? 1 : 0) + (f.resources !== 'shared' ? 1 : 0) + (f.independents ? 0 : 1) + (f.onlyRunning ? 1 : 0) + (f.group ? 1 : 0) + (f.depth ? 1 : 0),
  );
</script>

<svelte:window onkeydown={onKey} />

{#snippet edgeRow(e: GEdge, id: string)}
  {@const o = other(e, id)}
  <div class="edge" class:rejected={e.review === 'rejected'}>
    <div class="edge-top">
      <button class="node-link" onclick={() => select(o.id)}><span class="dot" style:background={dotColor(o)}></span>{o.label}</button>
      <span class="conf {e.confidence}" title={e.review === 'confirmed' ? 'Confirmada por você' : e.manualId ? 'Criada por você' : `Detectada como ${confidenceLabel[e.detectedAs].toLowerCase()}`}>
        {e.review === 'rejected' ? 'Descartada' : confidenceLabel[e.confidence]}{e.review === 'confirmed' || e.manualId ? ' ✓' : ''}
      </span>
    </div>
    <div class="edge-label">{kindLabel[e.kind]} · {e.label}</div>
    {#if e.statusNote && e.status !== 'idle'}<div class="edge-status {e.status}">{e.statusNote}</div>{/if}
    {#if e.note}<div class="edge-label">{e.note}</div>{/if}
    {#if e.evidence.length}
      <details>
        <summary>{e.evidence.length} evidência{e.evidence.length > 1 ? 's' : ''}</summary>
        {#each e.evidence as ev}
          <div class="evidence"><span class="mono where">{ev.where}</span><span class="mono">{ev.text}</span></div>
        {/each}
      </details>
    {/if}
    <div class="edge-actions">
      {#if e.manualId}
        <button class="mini" onclick={() => editManual(e)}><Icon name="edit" size={11} /> editar</button>
      {:else if e.kind !== 'part' && e.kind !== 'profile'}
        {#if e.review}
          <button class="mini" onclick={() => review(e, null)}>desfazer revisão</button>
        {:else}
          {#if e.confidence !== 'confirmed'}<button class="mini ok" onclick={() => review(e, 'confirmed')}><Icon name="check" size={11} /> confirmar</button>{/if}
          <button class="mini no" onclick={() => review(e, 'rejected')}><Icon name="x" size={11} /> descartar</button>
        {/if}
      {/if}
      <button class="mini" onclick={() => (selected = { type: 'edge', id: e.id })}>ver no mapa</button>
    </div>
  </div>
{/snippet}

<div class="eco" class:no-side={!f.side}>
  <div class="stage">
    {#if app.loaded && !graph.nodes.length}
      <div class="empty">
        <h2>Nenhum projeto ainda</h2>
        <p class="muted">Adicione projetos no Painel para ver como eles se conectam.</p>
      </div>
    {:else}
      <Graph bind:this={graphEl} nodes={view.nodes} edges={view.edges} {selected} levels={highlight.levels} edgeLevels={highlight.edges} matches={matchSet} {reduced} onselect={(s) => (selected = s)} />
    {/if}

    <div class="toolbar">
      <button class="tool" class:on={filtersOpen || activeFilters} onclick={() => (filtersOpen = !filtersOpen)}>
        <Icon name="layers" size={14} /> Filtros{#if activeFilters}<span class="badge">{activeFilters}</span>{/if}
      </button>
      <div class="seg" title="Confiança das conexões">
        {#each ['confirmed', 'probable', 'hypothesis'] as const as c}
          <button class:on={f.conf[c]} title={`${confidenceLabel[c]}s`} onclick={() => (f.conf[c] = !f.conf[c])}><span class="line {c}"></span><span class="txt">{confidenceLabel[c]}s</span></button>
        {/each}
      </div>
      {#if selNode}
        <div class="seg" title="Mostrar só a vizinhança do selecionado">
          {#each [[0, 'Tudo'], [1, '1 nível'], [2, '2 níveis']] as const as [d, l]}
            <button class:on={f.depth === d} onclick={() => (f.depth = d)}>{l}</button>
          {/each}
        </div>
      {/if}
    </div>

    {#if filtersOpen}
      <button class="backdrop" aria-label="Fechar filtros" onclick={() => (filtersOpen = false)}></button>
      <div class="filters">
        <div class="fgroup">
          <h4>Tipos de conexão</h4>
          {#each Object.keys(kindLabel) as k}
            {@const kk = k as EdgeKind}
            <label class="check"><input type="checkbox" bind:checked={f.kinds[kk]} /> {kindLabel[kk]}</label>
          {/each}
          <label class="check"><input type="checkbox" bind:checked={f.conf.rejected} /> Mostrar descartadas</label>
        </div>
        <div class="fgroup">
          <h4>Serviços e recursos</h4>
          <div class="seg block">
            {#each [['shared', 'Compartilhados'], ['all', 'Todos'], ['none', 'Nenhum']] as const as [v, l]}
              <button class:on={f.resources === v} onclick={() => (f.resources = v)}>{l}</button>
            {/each}
          </div>
          <h4>Projetos</h4>
          <label class="check"><input type="checkbox" bind:checked={f.independents} /> Mostrar independentes</label>
          <label class="check"><input type="checkbox" bind:checked={f.onlyRunning} /> Só o que está rodando</label>
          {#if groups.length}
            <select class="field small-field" bind:value={f.group}>
              <option value="">Todos os grupos</option>
              {#each groups as g}<option value={g}>{g}</option>{/each}
            </select>
          {/if}
          <button class="link-btn" onclick={() => (f = { ...structuredClone(DEFAULT), side: f.side, legend: f.legend })}>restaurar padrão</button>
        </div>
      </div>
    {/if}

    <div class="zoom">
      <button class="tool icon" title="Aproximar (+)" onclick={() => graphEl?.zoom(1.25)}><Icon name="plus" size={14} /></button>
      <button class="tool icon" title="Afastar (-)" onclick={() => graphEl?.zoom(0.8)}><span class="minus"></span></button>
      <button class="tool icon" title="Enquadrar tudo (F ou duplo clique no fundo)" onclick={() => graphEl?.fit()}><Icon name="search" size={14} /></button>
      <button class="tool icon" title="Reorganizar (solta os nós fixados)" onclick={() => graphEl?.resetLayout()}><Icon name="refresh" size={14} /></button>
      <button class="tool icon" class:on={f.side} title={f.side ? 'Esconder painel' : 'Mostrar painel'} onclick={() => (f.side = !f.side)}><Icon name="chevron" size={14} /></button>
    </div>

    {#if f.legend}
      <div class="legend">
        <button class="legend-x" title="Esconder legenda" onclick={() => (f.legend = false)}><Icon name="x" size={11} /></button>
        <div class="lg-row"><span class="ldot" style:background="#5fbf8a"></span>rodando <span class="ldot" style:background="#e6b23e"></span>ok <span class="ldot" style:background="#f08c3a"></span>atenção <span class="ldot hollow"></span>pasta ausente <span class="lhex"></span>serviço</div>
        <div class="lg-row"><span class="line confirmed"></span>confirmada <span class="line probable"></span>provável <span class="line hypothesis"></span>hipótese</div>
        <div class="lg-row"><span class="lk" style:background="#e6b23e"></span>dependência <span class="lk" style:background="#59c3e0"></span>porta <span class="lk" style:background="#8a7cc4"></span>perfil <span class="lk" style:background="#e5645b"></span>com problema</div>
        <div class="lg-row muted">A → B: A usa B · partículas: fluxo ativo · arraste para fixar, duplo clique solta</div>
      </div>
    {:else}
      <button class="tool legend-open" onclick={() => (f.legend = true)}>Legenda</button>
    {/if}
  </div>

  {#if f.side}
    <aside class="side">
      {#if selNode}
        {@const n = selNode}
        <div class="head">
          <span class="dot big" style:background={dotColor(n)}></span>
          <div class="title">
            <h2>{n.label}</h2>
            <span class="muted">{n.type === 'resource' ? `${categoryLabel[n.category ?? 'external'] ?? 'Serviço'} · ${n.tag}` : n.tag || (n.type === 'part' ? 'parte' : 'projeto')}</span>
          </div>
          <button class="icon-btn" title="Fechar (Esc)" onclick={() => (selected = null)}><Icon name="x" size={15} /></button>
        </div>
        {#if n.notes.length || n.group}
          <div class="chips">
            {#if n.group}<span class="chip accent">{n.group}</span>{/if}
            {#each n.notes as note}
              <span class="chip" class:ok={note.startsWith('Rodando')} class:warn={note.startsWith('Depend') || note.includes('sem commit')} class:danger={note.startsWith('Pasta')}>{note}</span>
            {/each}
          </div>
        {/if}
        {#if n.path}<div class="path mono" title={n.path}><bdi>{n.path}</bdi></div>{/if}
        {#if n.project && n.project.exists}
          <div class="actions">
            <button class="btn small" onclick={() => openTerminal(n)}><Icon name="terminal" size={13} /> Terminal</button>
            <button class="icon-btn" title="Abrir no editor" onclick={() => call('open_editor', { path: n.path })}><Icon name="code" size={15} /></button>
            <button class="icon-btn" title="Abrir no Explorer" onclick={() => call('open_explorer', { path: n.path })}><Icon name="folder" size={15} /></button>
            {#if n.livePorts.length}
              <button class="icon-btn live" title={`Abrir http://localhost:${n.livePorts[0]}`} onclick={() => openUrl(`http://localhost:${n.livePorts[0]}`)}><Icon name="globe" size={15} /></button>
            {/if}
            <span class="spacer"></span>
            <button class="btn small ghost" onclick={() => (editing = { from: n.path, to: '', kind: 'api' })}><Icon name="plus" size={12} /> Conexão</button>
          </div>
        {/if}

        {#if nodeEdges}
          {#if n.type !== 'resource'}
            <div class="impact" class:none={!nodeEdges.impact}>
              <strong>{nodeEdges.impact}</strong>
              <span>{nodeEdges.impact === 1 ? 'projeto seria afetado' : 'projetos seriam afetados'} se {n.label} parar ou mudar{nodeEdges.impact ? '' : ' — nenhum depende dele'}</span>
            </div>
          {/if}
          {#if n.unit && (n.unit.ports.length || n.unit.packages.length)}
            <section>
              <h3>Identidade</h3>
              <div class="chips">
                {#each n.unit.packages as p}<span class="chip mono">{p}</span>{/each}
                {#each n.unit.ports as p}
                  <span class="chip mono" class:ok={n.livePorts.includes(p.port)} title={`${p.evidence.file}${p.evidence.line ? `:${p.evidence.line}` : ''} ${p.evidence.text}`}>:{p.port}{p.explicit ? '' : ' (padrão)'}</span>
                {/each}
              </div>
            </section>
          {/if}
          <section>
            <h3>{n.type === 'resource' ? 'Usado por' : 'Usa / depende de'} <span class="count">{n.type === 'resource' ? nodeEdges.usedBy.length : nodeEdges.uses.length}</span></h3>
            {#each n.type === 'resource' ? nodeEdges.usedBy : nodeEdges.uses as e (e.id)}{@render edgeRow(e, n.id)}{:else}<p class="muted small">Nada encontrado.</p>{/each}
          </section>
          {#if n.type !== 'resource'}
            <section>
              <h3>Usado por <span class="count">{nodeEdges.usedBy.length}</span></h3>
              {#each nodeEdges.usedBy as e (e.id)}{@render edgeRow(e, n.id)}{:else}<p class="muted small">Nenhum projeto usa este diretamente.</p>{/each}
            </section>
          {/if}
          {#if nodeEdges.indirectUp.length || nodeEdges.indirectDown.length}
            <section>
              <h3>Indiretos</h3>
              {#if nodeEdges.indirectUp.length}
                <p class="muted small">Dependem dele por outro projeto:</p>
                <div class="chips">{#each nodeEdges.indirectUp as x}<button class="chip btnchip" onclick={() => select(x.node.id)}><span class="dot" style:background={dotColor(x.node)}></span>{x.node.label} <span class="faint">{x.d} níveis</span></button>{/each}</div>
              {/if}
              {#if nodeEdges.indirectDown.length}
                <p class="muted small">Ele depende, por outro projeto, de:</p>
                <div class="chips">{#each nodeEdges.indirectDown as x}<button class="chip btnchip" onclick={() => select(x.node.id)}><span class="dot" style:background={dotColor(x.node)}></span>{x.node.label} <span class="faint">{x.d} níveis</span></button>{/each}</div>
              {/if}
            </section>
          {/if}
          {#if nodeEdges.related.length}
            <section>
              <h3>Relacionados <span class="count">{nodeEdges.related.length}</span></h3>
              {#each nodeEdges.related as e (e.id)}{@render edgeRow(e, n.id)}{/each}
            </section>
          {/if}
          {#if n.unit?.truncated}<p class="muted small">Projeto grande: só os primeiros 1500 arquivos foram lidos.</p>{/if}
        {/if}
      {:else if selEdge}
        {@const e = selEdge}
        {@const a = graph.byId.get(e.from)!}
        {@const b = graph.byId.get(e.to)!}
        <div class="head">
          <div class="title">
            <h2>{kindLabel[e.kind]}</h2>
            <span class="muted">{confidenceLabel[e.confidence]}{e.review === 'confirmed' ? ' por você' : ''}{e.review === 'rejected' ? ' · descartada' : ''}</span>
          </div>
          <button class="icon-btn" title="Fechar (Esc)" onclick={() => (selected = null)}><Icon name="x" size={15} /></button>
        </div>
        <div class="flow">
          <button class="node-link" onclick={() => select(a.id)}><span class="dot" style:background={dotColor(a)}></span>{a.label}</button>
          <span class="arrow">{e.directed ? '→' : '↔'}</span>
          <button class="node-link" onclick={() => select(b.id)}><span class="dot" style:background={dotColor(b)}></span>{b.label}</button>
        </div>
        <section>{@render edgeRow(e, a.id)}</section>
        <p class="muted small">
          {#if e.confidence === 'confirmed'}Confirmada: declarada em manifesto, criada ou validada por você.
          {:else if e.confidence === 'probable'}Provável: há evidência concreta (porta, endereço ou nome de pacote), mas não uma declaração explícita.
          {:else}Hipótese: indício fraco (porta padrão, várias candidatas ou menção no README). Confirme ou descarte.{/if}
        </p>
      {:else}
        <div class="head">
          <div class="title">
            <h2>Ecossistema</h2>
            <span class="muted">
              {#if analyzing}Analisando arquivos…{:else if analysis}{analysis.files} arquivos lidos em {analysis.ms < 1000 ? `${analysis.ms} ms` : `${(analysis.ms / 1000).toFixed(1)} s`} · {ago(analysis.at)}{:else if failed}Falha na análise{:else}Preparando…{/if}
            </span>
          </div>
          <button class="icon-btn" class:spin={analyzing} title="Reanalisar os arquivos" onclick={() => analyze(true)}><Icon name="refresh" size={15} /></button>
        </div>
        {#if failed}<p class="error">{failed}</p>{/if}
        {#if query}
          <section>
            <h3>Busca <span class="count">{matches.length}</span></h3>
            {#each matches.slice(0, 12) as m}
              <button class="row-btn" onclick={() => select(m.id)}><span class="dot" style:background={dotColor(m)}></span>{m.label}<span class="faint">{m.type === 'resource' ? 'serviço' : m.type === 'part' ? 'parte' : ''}</span></button>
            {:else}<p class="muted small">Nada encontrado no mapa.</p>{/each}
          </section>
        {/if}
        <div class="stats">
          <div class="stat"><strong>{graph.nodes.filter((n) => n.type === 'project').length}</strong><span>projetos</span></div>
          <div class="stat"><strong>{intel.counts.confirmed + intel.counts.probable + intel.counts.hypothesis}</strong><span>conexões</span></div>
          <div class="stat"><strong class:ok={intel.live > 0}>{intel.live}</strong><span>rodando</span></div>
          <div class="stat"><strong class:warn={intel.health < 80}>{intel.health}%</strong><span>saúde</span></div>
        </div>
        <div class="bar" title="Confirmadas, prováveis e hipóteses">
          {#each ['confirmed', 'probable', 'hypothesis'] as const as c}
            {#if intel.counts[c]}<span class="seg-{c}" style:flex={intel.counts[c]}>{intel.counts[c]} {confidenceLabel[c].toLowerCase()}{intel.counts[c] > 1 ? 's' : ''}</span>{/if}
          {/each}
        </div>

        {#if intel.broken.length || intel.cycles.length}
          <section>
            <h3>Atenção <span class="count">{intel.broken.length + intel.cycles.length}</span></h3>
            {#each intel.broken.slice(0, 6) as e (e.id)}
              <button class="alert" onclick={() => (selected = { type: 'edge', id: e.id })}><Icon name="alert" size={13} /><span>{e.statusNote}</span></button>
            {/each}
            {#each intel.cycles as c}
              <button class="alert" onclick={() => select(c[0].id)}><Icon name="refresh" size={13} /><span>Dependência circular: {c.map((x) => x.label).join(' → ')} → {c[0].label}</span></button>
            {/each}
          </section>
        {/if}

        {#if intel.critical.length}
          <section>
            <h3>Pontos críticos</h3>
            <p class="muted small">Projetos de que mais outros dependem (direta ou indiretamente).</p>
            {#each intel.critical as c}
              <button class="row-btn" onclick={() => select(c.node.id)}>
                <span class="dot" style:background={dotColor(c.node)}></span>{c.node.label}
                <span class="meter"><span style:width={`${(c.dependents / intel.critical[0].dependents) * 100}%`}></span></span>
                <span class="faint">{c.dependents}</span>
              </button>
            {/each}
          </section>
        {/if}

        {#if intel.shared.length}
          <section>
            <h3>Recursos compartilhados <span class="count">{intel.shared.length}</span></h3>
            {#each intel.shared as s}
              <button class="row-btn" onclick={() => select(s.node.id)} title={s.users.map((u) => u.label).join(', ')}>
                <span class="hex" style:background={dotColor(s.node)}></span>{s.node.label}<span class="faint">{s.users.length} projetos</span>
              </button>
            {/each}
          </section>
        {/if}

        {#if intel.pending.length}
          <section>
            <h3>Aguardando validação <span class="count">{intel.pending.length}</span></h3>
            <p class="muted small">Conexões detectadas que ainda não foram confirmadas.</p>
            {#each intel.pending.slice(0, 8) as e (e.id)}
              {@const a = graph.byId.get(e.from)!}
              {@const b = graph.byId.get(e.to)!}
              <div class="pending">
                <button class="pending-main" onclick={() => (selected = { type: 'edge', id: e.id })}>
                  <span>{a.label} → {b.label}</span>
                  <span class="faint">{kindLabel[e.kind]} · {confidenceLabel[e.confidence].toLowerCase()}</span>
                </button>
                <button class="icon-btn ok" title="Confirmar" onclick={() => review(e, 'confirmed')}><Icon name="check" size={13} /></button>
                <button class="icon-btn no" title="Descartar" onclick={() => review(e, 'rejected')}><Icon name="x" size={13} /></button>
              </div>
            {/each}
            {#if intel.pending.length > 8}<p class="muted small">Mais {intel.pending.length - 8} — selecione um projeto para ver todas.</p>{/if}
          </section>
        {/if}

        {#if intel.independents.length}
          <section>
            <h3>Independentes <span class="count">{intel.independents.length}</span></h3>
            <p class="muted small">Sem conexões encontradas com outros projetos ou serviços.</p>
            <div class="chips">
              {#each intel.independents as n}<button class="chip btnchip" onclick={() => select(n.id)}><span class="dot" style:background={dotColor(n)}></span>{n.label}</button>{/each}
            </div>
          </section>
        {/if}

        <button class="btn small new-link" onclick={() => (editing = { from: '', to: '', kind: 'api' })}><Icon name="plus" size={13} /> Nova conexão manual</button>
        <p class="muted small foot">A análise lê manifestos, .env, configurações e código de cada projeto. Valores secretos não são guardados: só endereços e portas.</p>
      {/if}
    </aside>
  {/if}
</div>

{#if editing}
  <LinkEditor link={editing} onclose={() => (editing = null)} />
{/if}

<style>
  .eco {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: 1fr 340px;
    position: relative;
  }
  .eco.no-side {
    grid-template-columns: 1fr;
  }
  .stage {
    position: relative;
    min-width: 0;
    overflow: hidden;
  }
  .empty {
    position: absolute;
    inset: 0;
    display: grid;
    place-content: center;
    text-align: center;
  }
  .empty h2 {
    margin: 0 0 6px;
    font-size: 18px;
  }
  .toolbar {
    position: absolute;
    top: 12px;
    left: 12px;
    right: 200px;
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    z-index: 5;
    pointer-events: none;
  }
  .toolbar > * {
    pointer-events: auto;
  }
  .tool {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 10px;
    border-radius: 8px;
    background: rgba(22, 23, 27, 0.88);
    border: 1px solid var(--line);
    color: var(--muted);
    backdrop-filter: blur(6px);
    font-size: 12.5px;
  }
  .tool:hover,
  .tool.on {
    color: var(--text);
    border-color: #33363d;
  }
  .tool.icon {
    width: 30px;
    padding: 0;
    justify-content: center;
  }
  .minus {
    width: 11px;
    height: 1.8px;
    background: currentColor;
    border-radius: 1px;
  }
  .badge {
    min-width: 16px;
    height: 16px;
    padding: 0 4px;
    border-radius: 8px;
    background: var(--accent);
    color: #17130a;
    font-size: 10.5px;
    font-weight: 700;
    line-height: 16px;
    text-align: center;
  }
  .seg {
    display: inline-flex;
    height: 30px;
    padding: 2px;
    gap: 2px;
    border-radius: 8px;
    background: rgba(22, 23, 27, 0.88);
    border: 1px solid var(--line);
    backdrop-filter: blur(6px);
  }
  .seg button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 0 9px;
    border-radius: 6px;
    font-size: 12px;
    color: var(--faint);
  }
  .seg button.on {
    color: var(--text);
    background: var(--raise);
  }
  .seg.block {
    display: flex;
    width: 100%;
  }
  .seg.block button {
    flex: 1;
    justify-content: center;
  }
  .line {
    display: inline-block;
    width: 16px;
    height: 0;
    border-top: 2px solid var(--accent);
  }
  .line.probable {
    border-top-style: dashed;
  }
  .line.hypothesis {
    border-top-style: dotted;
    opacity: 0.8;
  }
  .filters {
    position: absolute;
    top: 50px;
    left: 12px;
    z-index: 4;
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 18px;
    width: min(440px, calc(100% - 24px));
    padding: 14px 16px;
    border-radius: 12px;
    background: rgba(19, 20, 23, 0.97);
    border: 1px solid var(--line);
    box-shadow: 0 18px 50px rgba(0, 0, 0, 0.55);
  }
  .fgroup {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .fgroup h4 {
    margin: 4px 0 2px;
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--faint);
  }
  .check {
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 12.5px;
    cursor: pointer;
  }
  .check input {
    accent-color: var(--accent);
  }
  .small-field {
    height: 30px;
    font-size: 12.5px;
  }
  .link-btn {
    align-self: flex-start;
    margin-top: 6px;
    font-size: 11.5px;
    color: var(--faint);
  }
  .link-btn:hover {
    color: var(--text);
  }
  .zoom {
    position: absolute;
    top: 12px;
    right: 12px;
    display: flex;
    gap: 4px;
    z-index: 2;
  }
  .legend {
    position: absolute;
    left: 12px;
    bottom: 12px;
    z-index: 2;
    display: flex;
    flex-direction: column;
    gap: 5px;
    max-width: calc(100% - 24px);
    padding: 9px 30px 9px 12px;
    border-radius: 10px;
    background: rgba(19, 20, 23, 0.86);
    border: 1px solid var(--line-soft);
    backdrop-filter: blur(6px);
    font-size: 11.5px;
    color: var(--muted);
  }
  .legend-x {
    position: absolute;
    top: 6px;
    right: 6px;
    color: var(--faint);
  }
  .legend-open {
    position: absolute;
    left: 12px;
    bottom: 12px;
    z-index: 2;
  }
  .lg-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 5px 7px;
  }
  .ldot {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    margin-left: 4px;
  }
  .ldot:first-child,
  .lk:first-child,
  .line:first-child {
    margin-left: 0;
  }
  .ldot.hollow {
    border: 1.5px dashed #6b6e76;
  }
  .lhex,
  .hex {
    width: 10px;
    height: 10px;
    margin-left: 4px;
    background: #5aa9e6;
    clip-path: polygon(25% 5%, 75% 5%, 100% 50%, 75% 95%, 25% 95%, 0 50%);
    flex: none;
  }
  .lk {
    width: 14px;
    height: 2px;
    border-radius: 1px;
    margin-left: 4px;
  }
  .lg-row .line {
    margin-left: 4px;
  }

  /* Painel lateral */
  .side {
    min-height: 0;
    overflow-y: auto;
    padding: 16px 16px 24px;
    border-left: 1px solid var(--line-soft);
    background: var(--bg);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  @media (max-width: 1060px) {
    .eco {
      grid-template-columns: 1fr 300px;
    }
  }
  .stage {
    container-type: inline-size;
  }
  @container (max-width: 620px) {
    .seg .txt {
      display: none;
    }
    .lg-row.muted {
      display: none;
    }
  }
  .backdrop {
    position: absolute;
    inset: 0;
    z-index: 3;
    cursor: default;
  }
  .head {
    display: flex;
    align-items: flex-start;
    gap: 10px;
  }
  .title {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .title h2 {
    margin: 0;
    font-size: 16px;
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .title span {
    font-size: 12px;
  }
  .dot {
    display: inline-block;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    flex: none;
  }
  .dot.big {
    width: 12px;
    height: 12px;
    margin-top: 5px;
    box-shadow: 0 0 10px currentColor;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }
  .btnchip {
    cursor: pointer;
    gap: 6px;
  }
  .btnchip:hover {
    color: var(--text);
  }
  .path {
    font-size: 11.5px;
    color: var(--faint);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    direction: rtl;
    text-align: left;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .spacer {
    flex: 1;
  }
  .icon-btn.live {
    color: var(--ok);
  }
  .impact {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 12px;
    border-radius: 10px;
    background: linear-gradient(90deg, rgba(230, 178, 62, 0.1), transparent), var(--card);
    border: 1px solid var(--accent-line);
    font-size: 12.5px;
  }
  .impact strong {
    font-size: 22px;
    color: var(--accent);
    line-height: 1;
  }
  .impact.none {
    border-color: var(--line-soft);
    background: var(--card);
  }
  .impact.none strong {
    color: var(--faint);
  }
  section {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  h3 {
    margin: 6px 0 0;
    font-size: 11.5px;
    font-weight: 600;
    letter-spacing: 0.07em;
    text-transform: uppercase;
    color: var(--muted);
  }
  .count {
    font-weight: 400;
    color: var(--faint);
    letter-spacing: 0;
  }
  .small {
    font-size: 12px;
    margin: 0;
  }
  .faint {
    color: var(--faint);
    font-size: 11.5px;
  }
  .edge {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 9px 10px;
    border-radius: 9px;
    background: var(--card);
    border: 1px solid var(--line-soft);
  }
  .edge.rejected {
    opacity: 0.55;
  }
  .edge-top {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .node-link {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    font-weight: 600;
    text-align: left;
    overflow-wrap: anywhere;
  }
  .node-link:hover {
    color: var(--accent-hi);
  }
  .edge-top .node-link {
    flex: 1;
  }
  .conf {
    flex: none;
    height: 19px;
    padding: 0 7px;
    border-radius: 6px;
    font-size: 11px;
    line-height: 19px;
  }
  .conf.confirmed {
    color: var(--ok);
    background: var(--ok-bg);
  }
  .conf.probable {
    color: var(--accent);
    background: var(--accent-bg);
  }
  .conf.hypothesis {
    color: var(--muted);
    background: var(--raise);
  }
  .edge-label {
    font-size: 12px;
    color: var(--muted);
    overflow-wrap: anywhere;
  }
  .edge-status {
    font-size: 12px;
  }
  .edge-status.broken {
    color: var(--danger);
  }
  .edge-status.active {
    color: var(--ok);
  }
  details {
    font-size: 12px;
  }
  summary {
    cursor: pointer;
    color: var(--faint);
  }
  .evidence {
    display: flex;
    flex-direction: column;
    gap: 1px;
    margin-top: 5px;
    padding: 6px 8px;
    border-radius: 6px;
    background: var(--bg);
    font-size: 11.5px;
    overflow-wrap: anywhere;
    user-select: text;
  }
  .where {
    color: var(--accent);
  }
  .edge-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin-top: 2px;
  }
  .mini {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 22px;
    padding: 0 7px;
    border-radius: 6px;
    font-size: 11.5px;
    color: var(--muted);
    background: var(--raise);
  }
  .mini:hover {
    color: var(--text);
  }
  .mini.ok:hover,
  .icon-btn.ok:hover {
    color: var(--ok);
  }
  .mini.no:hover,
  .icon-btn.no:hover {
    color: var(--danger);
  }
  .flow {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    padding: 10px 12px;
    border-radius: 10px;
    background: var(--card);
    border: 1px solid var(--line-soft);
  }
  .arrow {
    color: var(--accent);
    font-size: 16px;
  }
  .stats {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 6px;
  }
  .stat {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 9px 10px;
    border-radius: 9px;
    background: var(--card);
    border: 1px solid var(--line-soft);
  }
  .stat strong {
    font-size: 19px;
    font-weight: 600;
    line-height: 1.1;
  }
  .stat strong.ok {
    color: var(--ok);
  }
  .stat strong.warn {
    color: var(--warn);
  }
  .stat span {
    font-size: 11px;
    color: var(--faint);
  }
  .bar {
    display: flex;
    gap: 2px;
    height: 20px;
    border-radius: 6px;
    overflow: hidden;
    font-size: 10.5px;
  }
  .bar span {
    display: flex;
    align-items: center;
    justify-content: center;
    min-width: 0;
    padding: 0 4px;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .seg-confirmed {
    background: rgba(95, 191, 138, 0.22);
    color: #a7e3c2;
  }
  .seg-probable {
    background: rgba(230, 178, 62, 0.2);
    color: #f0d08a;
  }
  .seg-hypothesis {
    background: var(--raise);
    color: var(--muted);
  }
  .alert {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 8px 10px;
    border-radius: 8px;
    background: var(--danger-bg);
    color: #f2b1ab;
    text-align: left;
    font-size: 12.5px;
  }
  .alert :global(svg) {
    flex: none;
    margin-top: 2px;
  }
  .row-btn {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: 30px;
    padding: 4px 8px;
    border-radius: 7px;
    text-align: left;
  }
  .row-btn:hover {
    background: var(--card);
  }
  .row-btn .faint {
    margin-left: auto;
  }
  .meter {
    flex: 1;
    height: 4px;
    margin-left: 6px;
    border-radius: 2px;
    background: var(--raise);
    overflow: hidden;
  }
  .meter span {
    display: block;
    height: 100%;
    background: linear-gradient(90deg, var(--accent), var(--accent-hi));
  }
  .row-btn .meter + .faint {
    margin-left: 0;
    min-width: 14px;
    text-align: right;
  }
  .pending {
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 2px 2px 2px 0;
    border-radius: 8px;
  }
  .pending:hover {
    background: var(--card);
  }
  .pending-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    padding: 4px 8px;
    text-align: left;
    font-size: 12.5px;
  }
  .pending-main span:first-child {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .new-link {
    align-self: flex-start;
    margin-top: 4px;
  }
  .foot {
    margin-top: 2px;
  }
  .error {
    margin: 0;
    color: var(--danger);
    font-size: 12px;
    user-select: text;
  }
  .spin :global(svg) {
    animation: spin 0.9s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
