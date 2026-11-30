// Layout por forças (sem dependências): repulsão entre nós, molas nas conexões,
// gravidade para o centro e coesão dos grupos. Posições fixadas pelo usuário ficam salvas.
import type { EdgeKind, GEdge, GNode } from './model';

export interface SimNode {
  id: string;
  x: number;
  y: number;
  vx: number;
  vy: number;
  r: number;
  pinned: boolean;
  /** Fase da "respiração" (movimento sutil). */
  phase: number;
  group?: string;
  parentId?: string;
  resource: boolean;
  degree: number;
}

const SPRING: Record<EdgeKind, [number, number]> = {
  // [comprimento, força]
  part: [62, 0.16],
  dependency: [150, 0.05],
  network: [150, 0.06],
  manual: [150, 0.05],
  resource: [120, 0.045],
  profile: [170, 0.015],
  mention: [200, 0.008],
};

const STORE = 'eco-layout-v1';

function loadPins(): Record<string, [number, number]> {
  try {
    return JSON.parse(localStorage.getItem(STORE) || '{}');
  } catch {
    return {};
  }
}

export class Sim {
  nodes = new Map<string, SimNode>();
  edges: { a: SimNode; b: SimNode; len: number; k: number }[] = [];
  alpha = 1;
  private pins = loadPins();

  /** Atualiza nós e conexões mantendo as posições de quem já estava na tela. */
  setGraph(nodes: GNode[], edges: GEdge[]) {
    const next = new Map<string, SimNode>();
    const degree = new Map<string, number>();
    for (const e of edges) {
      if (e.kind === 'part' || e.kind === 'profile') continue;
      degree.set(e.from, (degree.get(e.from) ?? 0) + 1);
      degree.set(e.to, (degree.get(e.to) ?? 0) + 1);
    }
    let added = 0;
    nodes.forEach((n, i) => {
      const old = this.nodes.get(n.id);
      const deg = degree.get(n.id) ?? 0;
      const r = n.type === 'resource' ? 7 + Math.min(5, deg * 0.8) : n.type === 'part' ? 6.5 + Math.min(4, deg) : 10 + Math.min(9, Math.sqrt(deg) * 3.2);
      if (old) {
        Object.assign(old, { r, group: n.group, parentId: n.parentId, resource: n.type === 'resource', degree: deg });
        next.set(n.id, old);
        return;
      }
      added++;
      const pin = this.pins[n.id];
      const parent = n.parentId ? next.get(n.parentId) ?? this.nodes.get(n.parentId) : undefined;
      // Espiral de Vogel: distribuição uniforme inicial.
      const a = i * 2.39996;
      const rad = 40 * Math.sqrt(i + 1);
      const x = pin ? pin[0] : parent ? parent.x + Math.cos(a) * 50 : Math.cos(a) * rad;
      const y = pin ? pin[1] : parent ? parent.y + Math.sin(a) * 50 : Math.sin(a) * rad;
      next.set(n.id, { id: n.id, x, y, vx: 0, vy: 0, r, pinned: !!pin, phase: Math.random() * Math.PI * 2, group: n.group, parentId: n.parentId, resource: n.type === 'resource', degree: deg });
    });
    const changed = added > 0 || next.size !== this.nodes.size;
    this.nodes = next;
    this.edges = edges
      .map((e) => {
        const a = next.get(e.from);
        const b = next.get(e.to);
        if (!a || !b) return null;
        const [len, k] = SPRING[e.kind];
        return { a, b, len: len + (a.r + b.r) * 0.6, k: e.confidence === 'hypothesis' ? k * 0.5 : k };
      })
      .filter((x): x is NonNullable<typeof x> => !!x);
    if (changed) this.alpha = Math.max(this.alpha, added > 3 ? 1 : 0.5);
  }

  tick() {
    if (this.alpha < 0.003) return false;
    const list = [...this.nodes.values()];
    const a = this.alpha;
    // Repulsão (n² é suficiente para algumas centenas de nós).
    for (let i = 0; i < list.length; i++) {
      const p = list[i];
      for (let j = i + 1; j < list.length; j++) {
        const q = list[j];
        let dx = q.x - p.x;
        let dy = q.y - p.y;
        let d2 = dx * dx + dy * dy;
        if (d2 < 0.01) {
          dx = Math.random() - 0.5;
          dy = Math.random() - 0.5;
          d2 = 0.5;
        }
        const d = Math.sqrt(d2);
        const charge = (p.resource ? 0.6 : 1) * (q.resource ? 0.6 : 1);
        let f = (2600 * charge * a) / Math.max(d2, 400);
        const min = p.r + q.r + 16;
        if (d < min) f += (min - d) * 0.4;
        const fx = (dx / d) * f;
        const fy = (dy / d) * f;
        p.vx -= fx;
        p.vy -= fy;
        q.vx += fx;
        q.vy += fy;
      }
    }
    // Molas.
    for (const e of this.edges) {
      const dx = e.b.x - e.a.x;
      const dy = e.b.y - e.a.y;
      const d = Math.sqrt(dx * dx + dy * dy) || 1;
      const f = (d - e.len) * e.k * a;
      const fx = (dx / d) * f;
      const fy = (dy / d) * f;
      e.a.vx += fx;
      e.a.vy += fy;
      e.b.vx -= fx;
      e.b.vy -= fy;
    }
    // Grupos se aproximam (formam "lobos").
    const groups = new Map<string, { x: number; y: number; n: number }>();
    for (const p of list) {
      if (!p.group) continue;
      const g = groups.get(p.group) ?? { x: 0, y: 0, n: 0 };
      g.x += p.x;
      g.y += p.y;
      g.n++;
      groups.set(p.group, g);
    }
    for (const p of list) {
      const g = p.group ? groups.get(p.group) : undefined;
      if (g && g.n > 1) {
        p.vx += (g.x / g.n - p.x) * 0.012 * a;
        p.vy += (g.y / g.n - p.y) * 0.012 * a;
      }
      // Sem conexões: gravidade fraca, ficam na periferia.
      const grav = p.degree ? 0.014 : 0.006;
      p.vx -= p.x * grav * a;
      p.vy -= p.y * grav * a;
    }
    for (const p of list) {
      if (p.pinned) {
        p.vx = p.vy = 0;
        continue;
      }
      p.vx *= 0.55;
      p.vy *= 0.55;
      const v = Math.hypot(p.vx, p.vy);
      if (v > 40) {
        p.vx *= 40 / v;
        p.vy *= 40 / v;
      }
      p.x += p.vx;
      p.y += p.vy;
    }
    this.alpha *= 0.982;
    return true;
  }

  reheat(v = 0.35) {
    this.alpha = Math.max(this.alpha, v);
  }

  pin(n: SimNode, on: boolean) {
    n.pinned = on;
    if (on) this.pins[n.id] = [Math.round(n.x), Math.round(n.y)];
    else delete this.pins[n.id];
    this.savePins();
  }

  resetLayout() {
    this.pins = {};
    this.savePins();
    let i = 0;
    for (const n of this.nodes.values()) {
      n.pinned = false;
      const a = i * 2.39996;
      const rad = 40 * Math.sqrt(++i);
      n.x = Math.cos(a) * rad;
      n.y = Math.sin(a) * rad;
      n.vx = n.vy = 0;
    }
    this.alpha = 1;
  }

  private savePins() {
    try {
      localStorage.setItem(STORE, JSON.stringify(this.pins));
    } catch {
      /* sem armazenamento: só não lembra */
    }
  }
}
