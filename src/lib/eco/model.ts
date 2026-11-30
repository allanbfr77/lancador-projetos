// Modelo do Ecossistema: junta a análise dos arquivos (backend), o que está rodando agora,
// os perfis, as partes e as conexões criadas/revisadas pelo usuário num único grafo.
import type { Analysis, Config, EcoUnit, Evidence, GitInfo, Project, Running } from '../api';

export type Confidence = 'confirmed' | 'probable' | 'hypothesis';
export type EdgeKind = 'dependency' | 'network' | 'resource' | 'manual' | 'profile' | 'part' | 'mention';
export type NodeType = 'project' | 'part' | 'resource';
export type Health = 'live' | 'ok' | 'warn' | 'missing';
export type EdgeStatus = 'active' | 'idle' | 'broken';

export interface GNode {
  id: string;
  type: NodeType;
  label: string;
  /** Texto curto: tipo de projeto ou categoria do serviço. */
  tag: string;
  path?: string;
  /** Projeto dono (para partes, o projeto principal). */
  project?: Project;
  unit?: EcoUnit;
  parentId?: string;
  group?: string;
  category?: string;
  host?: string;
  health: Health;
  notes: string[];
  running: boolean;
  livePorts: number[];
  /** Termos para a busca. */
  terms: string;
}

export interface GEdge {
  id: string;
  from: string;
  to: string;
  kind: EdgeKind;
  confidence: Confidence;
  /** Confiança original da detecção (antes da revisão do usuário). */
  detectedAs: Confidence;
  directed: boolean;
  label: string;
  evidence: (Evidence & { where: string })[];
  review?: 'confirmed' | 'rejected';
  /** Criada à mão (id da conexão salva). */
  manualId?: string;
  manualKind?: string;
  note?: string;
  status: EdgeStatus;
  statusNote?: string;
}

export interface Graph {
  nodes: GNode[];
  edges: GEdge[];
  byId: Map<string, GNode>;
}

export const kindLabel: Record<EdgeKind, string> = {
  dependency: 'Dependência',
  network: 'Comunicação (porta)',
  resource: 'Serviço',
  manual: 'Manual',
  profile: 'Perfil',
  part: 'Parte',
  mention: 'Menção',
};

export const confidenceLabel: Record<Confidence, string> = {
  confirmed: 'Confirmada',
  probable: 'Provável',
  hypothesis: 'Hipótese',
};

export const manualKinds: Record<string, string> = {
  api: 'Chamada de API',
  dados: 'Compartilha dados',
  dependencia: 'Dependência',
  evento: 'Evento / mensagem',
  outro: 'Outro',
};

export const categoryLabel: Record<string, string> = {
  database: 'Banco de dados',
  ai: 'IA',
  messaging: 'Mensagens',
  hosting: 'Hospedagem',
  payments: 'Pagamentos',
  api: 'API',
  external: 'Externo',
  lan: 'Rede local',
  local: 'Serviço local',
  unknown: 'Porta local',
};

/** Serviços conhecidos que rodam na máquina (quando nenhum projeto declara a porta). */
const LOCAL_SERVICES: Record<number, [string, string]> = {
  11434: ['Ollama', 'ai'],
  5432: ['PostgreSQL', 'database'],
  6379: ['Redis', 'database'],
  27017: ['MongoDB', 'database'],
  3306: ['MySQL', 'database'],
  1433: ['SQL Server', 'database'],
  54321: ['Supabase local', 'database'],
  54322: ['Supabase local (banco)', 'database'],
  5672: ['RabbitMQ', 'messaging'],
  9000: ['MinIO', 'database'],
  8188: ['ComfyUI', 'ai'],
  7860: ['Gradio / Stable Diffusion', 'ai'],
  1234: ['LM Studio', 'ai'],
  1883: ['MQTT', 'messaging'],
  9222: ['Chrome DevTools', 'local'],
};

const kindTag: Record<string, string> = {
  node: 'Node', rust: 'Rust', python: 'Python', go: 'Go', deno: 'Deno', dotnet: '.NET', docker: 'Docker', supabase: 'Supabase', web: 'HTML',
};

export interface BuildInput {
  projects: Project[];
  analysis: Analysis | null;
  running: Record<string, Running>;
  git: Record<string, GitInfo>;
  config: Config | null;
  keyOf: (p: string) => string;
  metaGroup: (path: string) => string | undefined;
}

const rankC = (c: Confidence) => (c === 'confirmed' ? 3 : c === 'probable' ? 2 : 1);

export function buildGraph(inp: BuildInput): Graph {
  const { keyOf } = inp;
  const nodes: GNode[] = [];
  const byId = new Map<string, GNode>();
  const add = (n: GNode) => {
    if (!byId.has(n.id)) {
      byId.set(n.id, n);
      nodes.push(n);
    }
  };
  const units = new Map<string, EcoUnit>((inp.analysis?.units ?? []).map((u) => [keyOf(u.path), u]));
  const runOf = (path: string) => {
    const r = inp.running[keyOf(path)];
    return r && (r.processes.length || r.ports.length) ? r : undefined;
  };

  for (const p of inp.projects) {
    const id = keyOf(p.path);
    const r = runOf(p.path);
    const notes: string[] = [];
    let health: Health = 'ok';
    if (!p.exists) {
      health = 'missing';
      notes.push('Pasta não encontrada');
    } else {
      if (r) {
        health = 'live';
        notes.push(r.ports.length ? `Rodando em :${r.ports.join(', :')}` : 'Rodando');
      }
      if (p.needsInstall) {
        if (health !== 'live') health = 'warn';
        notes.push('Dependências não instaladas');
      }
      const g = inp.git[id];
      if (g?.changes) notes.push(`${g.changes} alteraç${g.changes === 1 ? 'ão' : 'ões'} sem commit`);
      if (g?.branch && g.branch !== 'main' && g.branch !== 'master') notes.push(`Branch ${g.branch}`);
    }
    const u = units.get(id);
    add({
      id,
      type: 'project',
      label: p.name,
      tag: p.packageManager ?? kindTag[p.kinds.find((k) => kindTag[k]) ?? ''] ?? '',
      path: p.path,
      project: p,
      unit: u,
      group: inp.metaGroup(p.path),
      health,
      notes,
      running: !!r,
      livePorts: r?.ports ?? [],
      terms: [p.name, p.folder, p.path, ...(u?.packages ?? [])].join(' ').toLowerCase(),
    });
    for (const part of p.parts ?? []) {
      const pid = keyOf(part.path);
      const pu = units.get(pid);
      // O processo é atribuído ao projeto; a parte está rodando se a porta dela está em uso.
      const declared = (pu?.ports ?? []).map((x) => x.port);
      const live = (r?.ports ?? []).filter((x) => declared.includes(x));
      const partNotes = !p.exists ? ['Pasta não encontrada'] : live.length ? [`Rodando em :${live.join(', :')}`] : [];
      add({
        id: pid,
        type: 'part',
        label: part.name,
        tag: `parte de ${p.name}`,
        path: part.path,
        project: p,
        unit: pu,
        parentId: id,
        group: inp.metaGroup(p.path),
        health: !p.exists ? 'missing' : live.length ? 'live' : 'ok',
        notes: partNotes,
        running: live.length > 0,
        livePorts: live,
        terms: [p.name, part.name, part.path, ...(pu?.packages ?? [])].join(' ').toLowerCase(),
      });
    }
  }

  const edges = new Map<string, GEdge>();
  const unitPrefix = (u: EcoUnit | undefined) => {
    if (!u?.parent) return '';
    return (u.path.split(/[\\/]/).pop() ?? '') + '/';
  };
  const ev = (u: EcoUnit | undefined, e: Evidence) => ({ ...e, where: `${unitPrefix(u)}${e.file}${e.line ? `:${e.line}` : ''}` });
  const addEdge = (e: Omit<GEdge, 'id' | 'status' | 'detectedAs'> & { id?: string }) => {
    if (!byId.has(e.from) || !byId.has(e.to) || e.from === e.to) return;
    const id = e.id ?? `${e.kind}|${e.from}|${e.to}`;
    const cur = edges.get(id);
    if (cur) {
      if (rankC(e.confidence) > rankC(cur.confidence)) {
        cur.confidence = e.confidence;
        cur.detectedAs = e.confidence;
        cur.label = e.label;
      }
      for (const x of e.evidence) if (cur.evidence.length < 6 && !cur.evidence.some((y) => y.where === x.where)) cur.evidence.push(x);
      return;
    }
    edges.set(id, { ...e, id, detectedAs: e.confidence, status: 'idle' });
  };

  // 1. Dependências e menções encontradas nos arquivos.
  for (const s of inp.analysis?.edges ?? []) {
    const u = units.get(keyOf(s.from));
    addEdge({
      from: keyOf(s.from),
      to: keyOf(s.to),
      kind: s.kind === 'mention' ? 'mention' : 'dependency',
      confidence: s.confidence,
      directed: true,
      label: s.label,
      evidence: s.evidence.map((e) => ev(u, e)),
    });
  }

  // 2. Quem chama qual porta local.
  const portOwners = new Map<number, { id: string; tier: number; why: string }[]>();
  const pushOwner = (port: number, id: string, tier: number, why: string) => {
    const list = portOwners.get(port) ?? [];
    const cur = list.find((x) => x.id === id);
    if (cur) {
      if (tier > cur.tier) Object.assign(cur, { tier, why });
    } else list.push({ id, tier, why });
    portOwners.set(port, list);
  };
  for (const u of inp.analysis?.units ?? []) {
    for (const d of u.ports) pushOwner(d.port, keyOf(u.path), d.explicit ? 2 : 1, d.explicit ? `declara a porta ${d.port}` : `porta padrão ${d.port}`);
  }
  for (const n of nodes) {
    if (n.type === 'resource') continue;
    for (const port of n.livePorts) {
      // Projeto com partes: a porta fica com a parte que a declara, se houver.
      const partOwner = n.type === 'project' && nodes.find((x) => x.parentId === n.id && x.livePorts.includes(port));
      pushOwner(port, partOwner ? partOwner.id : n.id, 3, `porta ${port} em uso agora`);
    }
  }
  for (const u of inp.analysis?.units ?? []) {
    const from = keyOf(u.path);
    const fromNode = byId.get(from);
    for (const ref of u.refs) {
      const owners = (portOwners.get(ref.port) ?? []).filter((o) => o.id !== from && o.id !== fromNode?.parentId);
      const best = Math.max(0, ...owners.map((o) => o.tier));
      const top = owners.filter((o) => o.tier === best);
      if (top.length) {
        for (const o of top) {
          // Porta escrita ou em uso: provável; só porta padrão ou várias candidatas: hipótese.
          const conf: Confidence = best >= 2 && top.length === 1 ? 'probable' : 'hypothesis';
          addEdge({
            from,
            to: o.id,
            kind: 'network',
            confidence: conf,
            directed: true,
            label: `Chama localhost:${ref.port} (${o.why}${top.length > 1 ? `; ${top.length} candidatos` : ''})`,
            evidence: [ev(u, ref.evidence)],
          });
        }
        continue;
      }
      const svc = LOCAL_SERVICES[ref.port];
      const rid = `svc:${ref.port}`;
      add({
        id: rid,
        type: 'resource',
        label: svc ? svc[0] : `localhost:${ref.port}`,
        tag: svc ? `localhost:${ref.port}` : 'porta sem projeto conhecido',
        category: svc ? svc[1] : 'unknown',
        health: 'ok',
        notes: [],
        running: false,
        livePorts: [],
        terms: `${svc?.[0] ?? ''} localhost:${ref.port} ${ref.port}`.toLowerCase(),
      });
      addEdge({
        from,
        to: rid,
        kind: 'resource',
        confidence: svc ? 'probable' : 'hypothesis',
        directed: true,
        label: `Usa localhost:${ref.port}${svc ? ` (${svc[0]})` : ''}`,
        evidence: [ev(u, ref.evidence)],
      });
    }

    // 3. Serviços externos.
    for (const h of u.hosts) {
      const rid = `res:${h.host}`;
      add({
        id: rid,
        type: 'resource',
        label: h.label,
        tag: h.host,
        host: h.host,
        category: h.category,
        health: 'ok',
        notes: [],
        running: false,
        livePorts: [],
        terms: `${h.label} ${h.host} ${categoryLabel[h.category] ?? ''}`.toLowerCase(),
      });
      const known = !['external', 'lan'].includes(h.category);
      addEdge({
        from,
        to: rid,
        kind: 'resource',
        confidence: known ? 'confirmed' : 'probable',
        directed: true,
        label: `Usa ${h.label}`,
        evidence: h.evidence.map((e) => ev(u, e)),
      });
    }
  }

  // 4. Partes do mesmo projeto.
  for (const n of nodes) {
    if (n.type === 'part' && n.parentId) {
      addEdge({ from: n.parentId, to: n.id, kind: 'part', confidence: 'confirmed', directed: false, label: `${n.label} é parte de ${byId.get(n.parentId)?.label}`, evidence: [] });
    }
  }

  // 5. Perfis: projetos abertos juntos.
  const targetId = (path: string) => {
    const k = keyOf(path);
    return byId.has(k) ? k : undefined;
  };
  for (const pr of inp.config?.profiles ?? []) {
    const ids = [...new Set(pr.items.map((i) => targetId(i.project)).filter((x): x is string => !!x))];
    for (let i = 0; i + 1 < ids.length; i++) {
      const [a, b] = [ids[i], ids[i + 1]].sort();
      const id = `profile|${a}|${b}`;
      const cur = edges.get(id);
      if (cur) {
        cur.label += `, "${pr.name}"`;
        continue;
      }
      addEdge({ id, from: a, to: b, kind: 'profile', confidence: 'confirmed', directed: false, label: `Abertos juntos no perfil "${pr.name}"`, evidence: [] });
    }
  }

  // 6. Conexões criadas à mão.
  for (const l of inp.config?.links ?? []) {
    addEdge({
      id: `manual|${l.id}`,
      from: keyOf(l.from),
      to: keyOf(l.to),
      kind: 'manual',
      confidence: 'confirmed',
      directed: true,
      label: l.label || manualKinds[l.kind] || 'Conexão manual',
      evidence: [],
      manualId: l.id,
      manualKind: l.kind,
      note: l.note,
    });
  }

  // 7. Revisões do usuário.
  const reviews = inp.config?.linkReviews ?? {};
  for (const e of edges.values()) {
    const r = reviews[e.id];
    if (!r || e.manualId) continue;
    e.review = r;
    if (r === 'confirmed') e.confidence = 'confirmed';
  }

  // 8. Saúde de cada conexão.
  for (const e of edges.values()) {
    const a = byId.get(e.from)!;
    const b = byId.get(e.to)!;
    if (a.health === 'missing' || b.health === 'missing') {
      e.status = 'broken';
      e.statusNote = `${a.health === 'missing' ? a.label : b.label}: pasta não encontrada`;
    } else if (e.kind === 'network' || (e.kind === 'manual' && e.manualKind === 'api')) {
      if (a.running && b.running) {
        e.status = 'active';
        e.statusNote = 'Os dois lados estão rodando';
      } else if (a.running && !b.running) {
        e.status = 'broken';
        e.statusNote = `${a.label} está rodando, mas ${b.label} não`;
      }
    } else if (e.kind === 'resource' || e.kind === 'manual' || e.kind === 'dependency') {
      if (a.running && (b.type === 'resource' || b.running)) {
        e.status = 'active';
        e.statusNote = b.type === 'resource' ? `${a.label} está rodando` : 'Os dois lados estão rodando';
      }
    }
  }

  return { nodes, edges: [...edges.values()], byId };
}

// ---------- Análises ----------

/** Conexões que transportam dependência/informação (contam para impacto). */
export const FLOW: EdgeKind[] = ['dependency', 'network', 'resource', 'manual', 'mention'];

export interface Reach {
  /** id → distância (1 = direto). */
  down: Map<string, number>;
  up: Map<string, number>;
}

/** O que `id` usa (down) e quem depende de `id` (up), direta e indiretamente. */
export function reach(edges: GEdge[], id: string): Reach {
  const out = new Map<string, string[]>();
  const inc = new Map<string, string[]>();
  for (const e of edges) {
    if (!FLOW.includes(e.kind) || e.review === 'rejected') continue;
    (out.get(e.from) ?? out.set(e.from, []).get(e.from)!).push(e.to);
    (inc.get(e.to) ?? inc.set(e.to, []).get(e.to)!).push(e.from);
  }
  const bfs = (adj: Map<string, string[]>) => {
    const dist = new Map<string, number>();
    let frontier = [id];
    let d = 0;
    while (frontier.length) {
      d++;
      const next: string[] = [];
      for (const x of frontier) for (const y of adj.get(x) ?? []) if (y !== id && !dist.has(y)) {
        dist.set(y, d);
        next.push(y);
      }
      frontier = next;
    }
    return dist;
  };
  return { down: bfs(out), up: bfs(inc) };
}

/** Ciclos de dependência (componentes fortemente conexos com 2+ nós). */
export function cycles(edges: GEdge[]): string[][] {
  const adj = new Map<string, string[]>();
  for (const e of edges) {
    if (!['dependency', 'network', 'manual'].includes(e.kind) || e.review === 'rejected') continue;
    (adj.get(e.from) ?? adj.set(e.from, []).get(e.from)!).push(e.to);
  }
  let index = 0;
  const idx = new Map<string, number>();
  const low = new Map<string, number>();
  const stack: string[] = [];
  const on = new Set<string>();
  const out: string[][] = [];
  const strong = (v: string) => {
    idx.set(v, index);
    low.set(v, index++);
    stack.push(v);
    on.add(v);
    for (const w of adj.get(v) ?? []) {
      if (!idx.has(w)) {
        strong(w);
        low.set(v, Math.min(low.get(v)!, low.get(w)!));
      } else if (on.has(w)) low.set(v, Math.min(low.get(v)!, idx.get(w)!));
    }
    if (low.get(v) === idx.get(v)) {
      const comp: string[] = [];
      let w: string;
      do {
        w = stack.pop()!;
        on.delete(w);
        comp.push(w);
      } while (w !== v);
      if (comp.length > 1) out.push(comp.reverse());
    }
  };
  for (const v of adj.keys()) if (!idx.has(v)) strong(v);
  return out;
}

/** Projeto principal de um nó (a parte conta como o projeto dela). */
export const rootOf = (n: GNode) => n.parentId ?? n.id;

export interface Insights {
  independents: GNode[];
  shared: { node: GNode; users: GNode[] }[];
  critical: { node: GNode; dependents: number; direct: number }[];
  cycles: GNode[][];
  broken: GEdge[];
  pending: GEdge[];
  counts: Record<Confidence, number>;
  live: number;
  health: number;
}

export function insights(g: Graph, edges: GEdge[]): Insights {
  const flow = edges.filter((e) => FLOW.includes(e.kind) && e.review !== 'rejected');
  const touched = new Set<string>();
  for (const e of flow) {
    touched.add(rootOf(g.byId.get(e.from)!));
    touched.add(rootOf(g.byId.get(e.to)!));
  }
  const projects = g.nodes.filter((n) => n.type === 'project');
  const independents = projects.filter((n) => !touched.has(n.id));
  const shared = g.nodes
    .filter((n) => n.type === 'resource')
    .map((node) => {
      const users = new Map<string, GNode>();
      for (const e of flow) if (e.to === node.id) {
        const u = g.byId.get(e.from)!;
        users.set(rootOf(u), g.byId.get(rootOf(u))!);
      }
      return { node, users: [...users.values()] };
    })
    .filter((x) => x.users.length >= 2)
    .sort((a, b) => b.users.length - a.users.length);
  const critical = g.nodes
    .filter((n) => n.type !== 'resource')
    .map((node) => {
      const r = reach(edges, node.id);
      const roots = new Set([...r.up.keys()].map((k) => rootOf(g.byId.get(k)!)).filter((k) => k !== rootOf(node)));
      return { node, dependents: roots.size, direct: [...r.up.values()].filter((d) => d === 1).length };
    })
    .filter((x) => x.dependents > 0)
    .sort((a, b) => b.dependents - a.dependents || b.direct - a.direct)
    .slice(0, 6);
  const counts: Record<Confidence, number> = { confirmed: 0, probable: 0, hypothesis: 0 };
  for (const e of flow) counts[e.confidence]++;
  const pending = flow
    .filter((e) => !e.review && !e.manualId && e.confidence !== 'confirmed')
    .sort((a, b) => rankC(b.confidence) - rankC(a.confidence));
  const real = g.nodes.filter((n) => n.type !== 'resource');
  const okCount = real.filter((n) => n.health === 'live' || n.health === 'ok').length;
  return {
    independents,
    shared,
    critical,
    cycles: cycles(edges).map((c) => c.map((id) => g.byId.get(id)!)),
    broken: edges.filter((e) => e.status === 'broken' && e.review !== 'rejected'),
    pending,
    counts,
    live: projects.filter((n) => n.running).length,
    health: real.length ? Math.round((okCount / real.length) * 100) : 100,
  };
}

export function searchNodes(nodes: GNode[], q: string): GNode[] {
  const s = q.trim().toLowerCase();
  if (!s) return [];
  return nodes
    .map((n) => {
      const l = n.label.toLowerCase();
      const score = l === s ? 4 : l.startsWith(s) ? 3 : l.includes(s) ? 2 : n.terms.includes(s) ? 1 : 0;
      return [score, n] as const;
    })
    .filter(([s]) => s > 0)
    .sort((a, b) => b[0] - a[0] || a[1].label.localeCompare(b[1].label))
    .map(([, n]) => n);
}
