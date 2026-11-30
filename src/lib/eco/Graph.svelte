<script lang="ts">
  // Rede do ecossistema desenhada em canvas: zoom, arrastar, selecionar, partículas nas conexões ativas.
  import { onMount } from 'svelte';
  import type { GEdge, GNode } from './model';
  import { confidenceLabel, kindLabel } from './model';
  import { Sim, type SimNode } from './sim';

  export type Selection = { type: 'node' | 'edge'; id: string } | null;

  let {
    nodes,
    edges,
    selected,
    levels,
    edgeLevels,
    matches,
    reduced = false,
    onselect,
  }: {
    nodes: GNode[];
    edges: GEdge[];
    selected: Selection;
    /** Nós em destaque: 0 = selecionado, 1 = direto, 2+ = indireto. null = ninguém apagado. */
    levels: Map<string, number> | null;
    edgeLevels: Map<string, number> | null;
    matches: Set<string>;
    reduced?: boolean;
    onselect: (s: Selection) => void;
  } = $props();

  const FONT = "'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif";
  const HEALTH: Record<string, string> = { live: '#5fbf8a', ok: '#e6b23e', warn: '#f08c3a', missing: '#6b6e76' };
  const CATEGORY: Record<string, string> = {
    database: '#5aa9e6',
    ai: '#b48cf2',
    messaging: '#4fc1c6',
    hosting: '#8fa3bf',
    payments: '#7cc77a',
    api: '#9aa4b2',
    external: '#9aa4b2',
    lan: '#c9a27a',
    local: '#9aa4b2',
    unknown: '#6b6e76',
  };
  const EDGE: Record<string, string> = {
    dependency: '#e6b23e',
    network: '#59c3e0',
    manual: '#f1d27a',
    profile: '#8a7cc4',
    part: '#7b7e86',
    mention: '#9a9aa2',
  };

  let wrap: HTMLDivElement;
  let canvas: HTMLCanvasElement;
  let ctx: CanvasRenderingContext2D;
  let w = $state(0);
  let h = 0;
  let dpr = 1;
  const sim = new Sim();
  const cam = { x: 0, y: 0, k: 1 };
  let camTarget: { x: number; y: number; k: number } | null = null;
  let hover = $state<{ kind: 'node' | 'edge'; id: string; x: number; y: number } | null>(null);
  let fitted = false;
  let lastInteract = 0;
  /** Usuário moveu a câmera: não reenquadra sozinho. */
  let userMoved = false;
  let refitAt = 0;
  let lastIds = '';

  const nodeById = $derived(new Map(nodes.map((n) => [n.id, n])));
  const edgeById = $derived(new Map(edges.map((e) => [e.id, e])));

  $effect(() => {
    sim.setGraph(nodes, edges);
    lastInteract = performance.now();
    const ids = nodes.map((n) => n.id).join('|');
    if (fitted && ids !== lastIds && !userMoved) refitAt = performance.now() + 900;
    lastIds = ids;
  });

  // ---------- Câmera ----------
  const toWorld = (sx: number, sy: number) => ({ x: (sx - w / 2) / cam.k + cam.x, y: (sy - h / 2) / cam.k + cam.y });
  const toScreen = (x: number, y: number) => ({ x: (x - cam.x) * cam.k + w / 2, y: (y - cam.y) * cam.k + h / 2 });

  export function fit(animate = true) {
    const list = [...sim.nodes.values()];
    if (!list.length || !w) return;
    let [x0, y0, x1, y1] = [Infinity, Infinity, -Infinity, -Infinity];
    for (const n of list) {
      x0 = Math.min(x0, n.x - n.r);
      y0 = Math.min(y0, n.y - n.r);
      x1 = Math.max(x1, n.x + n.r);
      y1 = Math.max(y1, n.y + n.r + 18);
    }
    // Margens: barra de ferramentas em cima, legenda embaixo.
    const [pt, pb, px] = [64, 110, 60];
    const k = Math.min(1.6, Math.max(0.2, Math.min((w - px * 2) / Math.max(1, x1 - x0), (h - pt - pb) / Math.max(1, y1 - y0))));
    const t = { x: (x0 + x1) / 2, y: (y0 + y1) / 2 + (pb - pt) / 2 / k, k };
    userMoved = false;
    if (animate && !reduced) camTarget = t;
    else Object.assign(cam, t);
    lastInteract = performance.now();
  }

  export function focus(id: string) {
    const n = sim.nodes.get(id);
    if (!n) return;
    camTarget = { x: n.x, y: n.y, k: Math.max(cam.k, 1.15) };
    if (reduced) {
      Object.assign(cam, camTarget);
      camTarget = null;
    }
    lastInteract = performance.now();
  }

  export function zoom(f: number) {
    userMoved = true;
    camTarget = { x: cam.x, y: cam.y, k: clampK(cam.k * f) };
    lastInteract = performance.now();
  }

  export function resetLayout() {
    sim.resetLayout();
    fitted = false;
    lastInteract = performance.now();
  }

  const clampK = (k: number) => Math.min(3.2, Math.max(0.15, k));

  // ---------- Geometria das conexões ----------
  type Geo = { e: GEdge; a: SimNode; b: SimNode; cx: number; cy: number };
  function geometry(): Geo[] {
    const pairs = new Map<string, GEdge[]>();
    for (const e of edges) {
      const key = e.from < e.to ? `${e.from}|${e.to}` : `${e.to}|${e.from}`;
      (pairs.get(key) ?? pairs.set(key, []).get(key)!).push(e);
    }
    const out: Geo[] = [];
    for (const list of pairs.values()) {
      list.forEach((e, i) => {
        const a = sim.nodes.get(e.from);
        const b = sim.nodes.get(e.to);
        if (!a || !b) return;
        // Normal sempre do menor id para o maior: conexões opostas se separam.
        const [p, q] = e.from < e.to ? [a, b] : [b, a];
        const dx = q.x - p.x;
        const dy = q.y - p.y;
        const curv = 0.07 + (i - (list.length - 1) / 2) * 0.2;
        out.push({ e, a, b, cx: (a.x + b.x) / 2 - dy * curv, cy: (a.y + b.y) / 2 + dx * curv });
      });
    }
    return out;
  }

  const bez = (g: Geo, t: number) => {
    const u = 1 - t;
    return { x: u * u * g.a.x + 2 * u * t * g.cx + t * t * g.b.x, y: u * u * g.a.y + 2 * u * t * g.cy + t * t * g.b.y };
  };
  const tan = (g: Geo, t: number) => ({
    x: 2 * (1 - t) * (g.cx - g.a.x) + 2 * t * (g.b.x - g.cx),
    y: 2 * (1 - t) * (g.cy - g.a.y) + 2 * t * (g.b.y - g.cy),
  });

  function nodeColor(n: GNode) {
    if (n.type === 'resource') return CATEGORY[n.category ?? 'external'] ?? '#9aa4b2';
    return HEALTH[n.health];
  }
  function edgeColor(e: GEdge) {
    if (e.status === 'broken') return '#e5645b';
    if (e.kind === 'resource') {
      const t = nodeById.get(e.to);
      return t ? nodeColor(t) : '#9aa4b2';
    }
    return EDGE[e.kind] ?? '#9aa4b2';
  }

  function rgba(hex: string, a: number) {
    const v = parseInt(hex.slice(1), 16);
    return `rgba(${(v >> 16) & 255}, ${(v >> 8) & 255}, ${v & 255}, ${a})`;
  }
  function lighten(hex: string, f: number) {
    const v = parseInt(hex.slice(1), 16);
    const c = [(v >> 16) & 255, (v >> 8) & 255, v & 255].map((x) => Math.round(x + (255 - x) * f));
    return `rgb(${c[0]}, ${c[1]}, ${c[2]})`;
  }

  // ---------- Desenho ----------
  const dust = Array.from({ length: 90 }, () => ({ x: Math.random(), y: Math.random(), s: Math.random() * 1.2 + 0.3, a: Math.random() * 0.25 + 0.05 }));

  function draw(time: number) {
    const t = time / 1000;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.fillStyle = '#0b0c0e';
    ctx.fillRect(0, 0, w, h);
    const bg = ctx.createRadialGradient(w / 2, h / 2, 0, w / 2, h / 2, Math.max(w, h) * 0.7);
    bg.addColorStop(0, 'rgba(230, 178, 62, 0.045)');
    bg.addColorStop(0.5, 'rgba(90, 169, 230, 0.015)');
    bg.addColorStop(1, 'rgba(0, 0, 0, 0)');
    ctx.fillStyle = bg;
    ctx.fillRect(0, 0, w, h);
    // Poeira com paralaxe.
    for (const d of dust) {
      const x = (((d.x * w - cam.x * 0.15 * d.s) % w) + w) % w;
      const y = (((d.y * h - cam.y * 0.15 * d.s) % h) + h) % h;
      ctx.fillStyle = `rgba(236, 235, 231, ${d.a * (reduced ? 1 : 0.7 + 0.3 * Math.sin(t * 0.8 + d.x * 20))})`;
      ctx.fillRect(x, y, d.s, d.s);
    }

    ctx.save();
    ctx.translate(w / 2, h / 2);
    ctx.scale(cam.k, cam.k);
    ctx.translate(-cam.x, -cam.y);
    const breathe = (n: SimNode) => (reduced ? 0 : Math.sin(t * 0.6 + n.phase) * 1.6);

    // Grupos ("lobos").
    const groups = new Map<string, SimNode[]>();
    for (const n of sim.nodes.values()) if (n.group && !n.resource) (groups.get(n.group) ?? groups.set(n.group, []).get(n.group)!).push(n);
    for (const [name, list] of groups) {
      if (list.length < 2) continue;
      const cx = list.reduce((s, n) => s + n.x, 0) / list.length;
      const cy = list.reduce((s, n) => s + n.y, 0) / list.length;
      const r = Math.max(...list.map((n) => Math.hypot(n.x - cx, n.y - cy) + n.r)) + 46;
      const dim = levels ? 0.4 : 1;
      const g = ctx.createRadialGradient(cx, cy, r * 0.2, cx, cy, r);
      g.addColorStop(0, `rgba(230, 178, 62, ${0.05 * dim})`);
      g.addColorStop(1, 'rgba(230, 178, 62, 0)');
      ctx.fillStyle = g;
      ctx.beginPath();
      ctx.arc(cx, cy, r, 0, Math.PI * 2);
      ctx.fill();
      ctx.font = `600 ${11 / Math.max(cam.k, 0.5)}px ${FONT}`;
      ctx.textAlign = 'center';
      ctx.fillStyle = `rgba(230, 178, 62, ${0.45 * dim})`;
      ctx.fillText(name.toUpperCase(), cx, cy - r + 14 / Math.max(cam.k, 0.5));
    }

    // Conexões.
    const geos = geometry();
    for (const g of geos) {
      const e = g.e;
      const lvl = edgeLevels?.get(e.id);
      const sel = selected?.type === 'edge' && selected.id === e.id;
      const hov = hover?.kind === 'edge' && hover.id === e.id;
      const base = e.confidence === 'hypothesis' ? 0.42 : e.kind === 'profile' || e.kind === 'part' ? 0.38 : 0.6;
      const alpha = sel || hov ? 1 : edgeLevels ? (lvl === undefined ? 0.06 : lvl <= 1 ? 0.95 : 0.55) : base;
      const color = edgeColor(e);
      ctx.strokeStyle = rgba(color, alpha);
      ctx.lineWidth = (sel || hov ? 2.8 : lvl === 1 ? 2.2 : e.kind === 'part' ? 1.4 : 1.3) / Math.sqrt(Math.max(cam.k, 0.4));
      ctx.setLineDash(e.confidence === 'probable' ? [7, 5] : e.confidence === 'hypothesis' ? [1.5, 5] : e.review === 'rejected' ? [2, 7] : []);
      if (e.status === 'active' && !reduced) ctx.lineDashOffset = -t * 18;
      ctx.beginPath();
      ctx.moveTo(g.a.x, g.a.y);
      ctx.quadraticCurveTo(g.cx, g.cy, g.b.x, g.b.y);
      ctx.stroke();
      ctx.setLineDash([]);
      ctx.lineDashOffset = 0;
      if (e.directed) {
        const len = Math.hypot(g.b.x - g.a.x, g.b.y - g.a.y) || 1;
        const tt = Math.max(0.5, 1 - (g.b.r + 5) / len);
        const p = bez(g, tt);
        const d = tan(g, tt);
        const ang = Math.atan2(d.y, d.x);
        const s = 6.5 / Math.sqrt(Math.max(cam.k, 0.4));
        ctx.fillStyle = rgba(color, Math.min(1, alpha + 0.15));
        ctx.beginPath();
        ctx.moveTo(p.x + Math.cos(ang) * s, p.y + Math.sin(ang) * s);
        ctx.lineTo(p.x + Math.cos(ang + 2.5) * s, p.y + Math.sin(ang + 2.5) * s);
        ctx.lineTo(p.x + Math.cos(ang - 2.5) * s, p.y + Math.sin(ang - 2.5) * s);
        ctx.closePath();
        ctx.fill();
      }
      // Partículas: fluxo de informação na direção da conexão.
      if (!reduced && e.directed && alpha > 0.3 && (e.status === 'active' || e.confidence !== 'hypothesis')) {
        const active = e.status === 'active';
        const count = active ? 3 : 1;
        const speed = active ? 0.45 : 0.12;
        for (let i = 0; i < count; i++) {
          const ph = (t * speed + i / count + (e.id.length % 7) / 7) % 1;
          const p = bez(g, ph);
          const rad = (active ? 2.6 : 1.7) / Math.sqrt(Math.max(cam.k, 0.4));
          ctx.fillStyle = active ? lighten(color, 0.5) : rgba(color, 0.7);
          ctx.shadowColor = color;
          ctx.shadowBlur = active ? 10 : 4;
          ctx.beginPath();
          ctx.arc(p.x, p.y, rad, 0, Math.PI * 2);
          ctx.fill();
        }
        ctx.shadowBlur = 0;
      }
    }

    // Nós.
    const order = [...sim.nodes.values()].sort((a, b) => (levels?.has(a.id) ? 1 : 0) - (levels?.has(b.id) ? 1 : 0));
    for (const s of order) {
      const n = nodeById.get(s.id);
      if (!n) continue;
      const lvl = levels?.get(n.id);
      const isSel = selected?.type === 'node' && selected.id === n.id;
      const isHov = hover?.kind === 'node' && hover.id === n.id;
      const match = matches.has(n.id);
      const alpha = levels ? (lvl === undefined ? 0.14 : lvl <= 1 ? 1 : 0.6) : matches.size && !match ? 0.35 : 1;
      const x = s.x;
      const y = s.y + breathe(s);
      const r = s.r * (isHov ? 1.12 : 1);
      const color = nodeColor(n);
      ctx.globalAlpha = alpha;

      if (n.running && !reduced) {
        const ph = (t % 1.8) / 1.8;
        ctx.strokeStyle = rgba('#5fbf8a', 0.5 * (1 - ph));
        ctx.lineWidth = 1.5;
        ctx.beginPath();
        ctx.arc(x, y, r + 3 + ph * 16, 0, Math.PI * 2);
        ctx.stroke();
      }

      ctx.shadowColor = color;
      ctx.shadowBlur = n.health === 'missing' ? 0 : isSel ? 34 : n.running ? 24 : 15;
      const grad = ctx.createRadialGradient(x - r * 0.35, y - r * 0.35, r * 0.1, x, y, r);
      if (n.health === 'missing') {
        grad.addColorStop(0, '#2a2c31');
        grad.addColorStop(1, '#17181b');
      } else {
        grad.addColorStop(0, lighten(color, 0.55));
        grad.addColorStop(0.55, color);
        grad.addColorStop(1, rgba(color, 0.55));
      }
      ctx.fillStyle = grad;
      ctx.beginPath();
      if (n.type === 'resource') {
        for (let i = 0; i < 6; i++) {
          const a = (Math.PI / 3) * i + Math.PI / 6;
          const px = x + Math.cos(a) * r * 1.1;
          const py = y + Math.sin(a) * r * 1.1;
          i ? ctx.lineTo(px, py) : ctx.moveTo(px, py);
        }
        ctx.closePath();
      } else ctx.arc(x, y, r, 0, Math.PI * 2);
      ctx.fill();
      ctx.shadowBlur = 0;
      if (n.health === 'missing') {
        ctx.setLineDash([3, 3]);
        ctx.strokeStyle = '#6b6e76';
        ctx.lineWidth = 1.4;
        ctx.stroke();
        ctx.setLineDash([]);
      }
      if (n.type === 'project' && n.health !== 'missing') {
        // Núcleo: dá o aspecto de neurônio.
        ctx.fillStyle = 'rgba(255, 250, 235, 0.85)';
        ctx.beginPath();
        ctx.arc(x - r * 0.12, y - r * 0.12, Math.max(1.6, r * 0.22), 0, Math.PI * 2);
        ctx.fill();
      }
      if (n.health === 'warn' && n.type !== 'resource') {
        ctx.fillStyle = '#f08c3a';
        ctx.beginPath();
        ctx.arc(x + r * 0.75, y - r * 0.75, 3.4, 0, Math.PI * 2);
        ctx.fill();
      }
      if (isSel) {
        ctx.strokeStyle = 'rgba(255, 215, 0, 0.9)';
        ctx.lineWidth = 2;
        ctx.beginPath();
        ctx.arc(x, y, r + 5, 0, Math.PI * 2);
        ctx.stroke();
        ctx.setLineDash([4, 6]);
        ctx.lineDashOffset = reduced ? 0 : -t * 10;
        ctx.strokeStyle = 'rgba(255, 215, 0, 0.45)';
        ctx.beginPath();
        ctx.arc(x, y, r + 11, 0, Math.PI * 2);
        ctx.stroke();
        ctx.setLineDash([]);
        ctx.lineDashOffset = 0;
      } else if (match) {
        ctx.strokeStyle = 'rgba(236, 235, 231, 0.8)';
        ctx.lineWidth = 1.5;
        ctx.setLineDash([3, 3]);
        ctx.beginPath();
        ctx.arc(x, y, r + 5, 0, Math.PI * 2);
        ctx.stroke();
        ctx.setLineDash([]);
      }
      if (s.pinned) {
        ctx.fillStyle = 'rgba(236, 235, 231, 0.55)';
        ctx.beginPath();
        ctx.arc(x - r * 0.8, y - r * 0.8, 1.8, 0, Math.PI * 2);
        ctx.fill();
      }

      // Rótulo.
      const show =
        isSel || isHov || match || (lvl !== undefined && lvl <= 1) ||
        (n.type === 'project' && cam.k >= 0.4) || (n.type !== 'project' && cam.k >= 0.85);
      if (show) {
        const fs = (n.type === 'project' ? 12.5 : 11) / Math.max(Math.min(cam.k, 1.4), 0.55);
        ctx.font = `${n.type === 'project' ? 600 : 500} ${fs}px ${FONT}`;
        ctx.textAlign = 'center';
        ctx.textBaseline = 'top';
        const ty = y + r + 5 / cam.k;
        ctx.lineWidth = 3.5 / cam.k;
        ctx.strokeStyle = 'rgba(11, 12, 14, 0.9)';
        ctx.strokeText(n.label, x, ty);
        ctx.fillStyle = n.health === 'missing' ? '#8f929a' : n.type === 'project' ? '#ecebe7' : '#b9bbc1';
        ctx.fillText(n.label, x, ty);
        ctx.textBaseline = 'alphabetic';
      }
      ctx.globalAlpha = 1;
    }
    ctx.restore();
  }

  // ---------- Interação ----------
  function hitNode(sx: number, sy: number): SimNode | undefined {
    const p = toWorld(sx, sy);
    let best: SimNode | undefined;
    let bd = Infinity;
    for (const n of sim.nodes.values()) {
      const d = Math.hypot(n.x - p.x, n.y - p.y);
      const lim = n.r + Math.max(4, 8 / cam.k);
      if (d < lim && d < bd) {
        best = n;
        bd = d;
      }
    }
    return best;
  }
  function hitEdge(sx: number, sy: number): GEdge | undefined {
    const p = toWorld(sx, sy);
    const tol = 7 / cam.k;
    let best: GEdge | undefined;
    let bd = tol;
    for (const g of geometry()) {
      for (let i = 1; i < 16; i++) {
        const q = bez(g, i / 16);
        const d = Math.hypot(q.x - p.x, q.y - p.y);
        if (d < bd) {
          bd = d;
          best = g.e;
        }
      }
    }
    return best;
  }

  let drag: { mode: 'pan' | 'node'; node?: SimNode; sx: number; sy: number; cx: number; cy: number; moved: boolean; id: number } | null = null;

  function local(e: PointerEvent | WheelEvent | MouseEvent) {
    const r = canvas.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  }

  function onDown(e: PointerEvent) {
    if (e.button !== 0) return;
    const p = local(e);
    const n = hitNode(p.x, p.y);
    drag = { mode: n ? 'node' : 'pan', node: n, sx: p.x, sy: p.y, cx: cam.x, cy: cam.y, moved: false, id: e.pointerId };
    canvas.setPointerCapture(e.pointerId);
    camTarget = null;
    lastInteract = performance.now();
  }
  function onMove(e: PointerEvent) {
    const p = local(e);
    lastInteract = performance.now();
    if (drag) {
      if (Math.hypot(p.x - drag.sx, p.y - drag.sy) > 4) drag.moved = true;
      if (!drag.moved) return;
      if (drag.mode === 'pan') {
        cam.x = drag.cx - (p.x - drag.sx) / cam.k;
        cam.y = drag.cy - (p.y - drag.sy) / cam.k;
        userMoved = true;
      } else if (drag.node) {
        const wpt = toWorld(p.x, p.y);
        drag.node.x = wpt.x;
        drag.node.y = wpt.y;
        drag.node.pinned = true;
        sim.reheat(0.25);
      }
      hover = null;
      return;
    }
    const n = hitNode(p.x, p.y);
    if (n) hover = { kind: 'node', id: n.id, x: p.x, y: p.y };
    else {
      const ed = hitEdge(p.x, p.y);
      hover = ed ? { kind: 'edge', id: ed.id, x: p.x, y: p.y } : null;
    }
    canvas.style.cursor = hover ? 'pointer' : 'grab';
  }
  function onUp(e: PointerEvent) {
    if (!drag) return;
    const d = drag;
    drag = null;
    if (canvas.hasPointerCapture(e.pointerId)) canvas.releasePointerCapture(e.pointerId);
    if (d.moved) {
      if (d.mode === 'node' && d.node) sim.pin(d.node, true);
      return;
    }
    const p = local(e);
    if (d.node) return onselect({ type: 'node', id: d.node.id });
    const ed = hitEdge(p.x, p.y);
    onselect(ed ? { type: 'edge', id: ed.id } : null);
  }
  function onDbl(e: MouseEvent) {
    const p = local(e);
    const n = hitNode(p.x, p.y);
    if (n) {
      sim.pin(n, false);
      sim.reheat(0.4);
    } else fit();
  }
  function onWheel(e: WheelEvent) {
    e.preventDefault();
    const p = local(e);
    const before = toWorld(p.x, p.y);
    cam.k = clampK(cam.k * Math.exp(-e.deltaY * 0.0015));
    userMoved = true;
    const after = toWorld(p.x, p.y);
    cam.x += before.x - after.x;
    cam.y += before.y - after.y;
    camTarget = null;
    lastInteract = performance.now();
  }

  onMount(() => {
    ctx = canvas.getContext('2d')!;
    const resize = () => {
      dpr = window.devicePixelRatio || 1;
      w = wrap.clientWidth;
      h = wrap.clientHeight;
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
      canvas.style.width = `${w}px`;
      canvas.style.height = `${h}px`;
      lastInteract = performance.now();
      if (fitted && !userMoved) refitAt = performance.now() + 250;
    };
    const ro = new ResizeObserver(resize);
    ro.observe(wrap);
    resize();
    let raf = 0;
    let lastDraw = 0;
    const settleStart = performance.now();
    const frame = (now: number) => {
      raf = requestAnimationFrame(frame);
      const busy = sim.tick();
      // Ajusta o enquadramento enquanto o layout se acomoda na primeira vez.
      if (!fitted && sim.nodes.size) {
        if (now - settleStart < 1400) fit(false);
        else {
          fit(true);
          fitted = true;
        }
      }
      if (refitAt && now >= refitAt) {
        refitAt = 0;
        if (!userMoved) fit(true);
      }
      if (camTarget) {
        const f = 0.16;
        cam.x += (camTarget.x - cam.x) * f;
        cam.y += (camTarget.y - cam.y) * f;
        cam.k += (camTarget.k - cam.k) * f;
        if (Math.abs(camTarget.k - cam.k) < 0.002 && Math.hypot(camTarget.x - cam.x, camTarget.y - cam.y) < 0.3) {
          Object.assign(cam, camTarget);
          camTarget = null;
        }
      }
      // Parado: ~30 quadros por segundo (só partículas e respiração); sem movimento reduzido, quase nada.
      const interacting = busy || camTarget || drag || now - lastInteract < 600;
      const idleGap = reduced ? 1000 : 33;
      if (!interacting && now - lastDraw < idleGap) return;
      lastDraw = now;
      draw(now);
    };
    raf = requestAnimationFrame(frame);
    return () => {
      cancelAnimationFrame(raf);
      ro.disconnect();
    };
  });

  const tipNode = $derived(hover?.kind === 'node' ? nodeById.get(hover.id) : undefined);
  const tipEdge = $derived(hover?.kind === 'edge' ? edgeById.get(hover.id) : undefined);
</script>

<div class="graph" bind:this={wrap}>
  <canvas
    bind:this={canvas}
    onpointerdown={onDown}
    onpointermove={onMove}
    onpointerup={onUp}
    onpointerleave={() => { if (!drag) hover = null; }}
    ondblclick={onDbl}
    onwheel={onWheel}
    aria-label="Mapa do ecossistema de projetos"
  ></canvas>
  {#if hover && (tipNode || tipEdge)}
    <div class="tip" style:left={`${Math.min(hover.x + 14, w - 260)}px`} style:top={`${hover.y + 14}px`}>
      {#if tipNode}
        <strong>{tipNode.label}</strong>
        <span class="muted">{tipNode.tag}</span>
        {#each tipNode.notes.slice(0, 3) as n}<span>{n}</span>{/each}
      {:else if tipEdge}
        <strong>{nodeById.get(tipEdge.from)?.label} {tipEdge.directed ? '→' : '↔'} {nodeById.get(tipEdge.to)?.label}</strong>
        <span>{tipEdge.label}</span>
        <span class="muted">{kindLabel[tipEdge.kind]} · {confidenceLabel[tipEdge.confidence]}{tipEdge.review === 'rejected' ? ' · descartada' : ''}</span>
        {#if tipEdge.statusNote}<span class:bad={tipEdge.status === 'broken'}>{tipEdge.statusNote}</span>{/if}
      {/if}
    </div>
  {/if}
</div>

<style>
  .graph {
    position: absolute;
    inset: 0;
    overflow: hidden;
  }
  canvas {
    display: block;
    cursor: grab;
    touch-action: none;
  }
  canvas:active {
    cursor: grabbing;
  }
  .tip {
    position: absolute;
    z-index: 3;
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-width: 250px;
    padding: 8px 10px;
    border-radius: 8px;
    background: rgba(22, 23, 27, 0.96);
    border: 1px solid var(--line);
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.5);
    font-size: 12px;
    pointer-events: none;
  }
  .tip strong {
    font-size: 12.5px;
  }
  .bad {
    color: var(--danger);
  }
</style>
