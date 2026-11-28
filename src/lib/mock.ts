// Backend falso para ver e testar a interface no navegador (não vai no app real).
import type { Config, Project, Snapshot } from './api';

const P = 'C:\\Projetos';
const proj = (name: string, folder: string, kinds: string[], pm: string | null, scripts: [string, string][], extra: Partial<Project> = {}): Project => ({
  path: `${P}\\${folder}`,
  name,
  folder,
  kinds,
  packageManager: pm,
  scripts: scripts.map(([n, c]) => ({ name: n, command: c, source: kinds[0] === 'rust' ? 'cargo' : 'npm' })),
  exists: true,
  source: 'scan',
  needsInstall: false,
  hasGit: kinds.includes('git'),
  parts: [],
  ...extra,
});

export function createMock(emit: (ev: string, p?: unknown) => void) {
  const config: Config = {
    version: 1,
    roots: [P],
    scanDepth: 3,
    manual: ['D:\\antigo\\painel'],
    hidden: [],
    projects: {
      [`${P}\\Lyra`]: { favorite: true, notes: 'Porta 5173. Lembrar de subir o .env.' },
      [`${P}\\site-invb`]: { favorite: true, group: 'Igreja', commands: [{ name: 'deploy', cmd: 'vercel --prod' }] },
      [`${P}\\bot-escala`]: { favorite: true, group: 'Igreja' },
    },
    groups: ['Igreja'],
    profiles: [
      {
        id: 'p1',
        name: 'Site completo',
        items: [
          { project: `${P}\\site-invb`, command: 'bun run dev' },
          { project: `${P}\\api-invb`, command: 'bun dev:start' },
          { project: `${P}\\bot-escala`, command: 'npm start' },
        ],
      },
    ],
    recents: [{ path: `${P}\\api-invb`, at: 1764300000 }],
    settings: {
      terminal: 'wt',
      shell: 'powershell',
      wtReuseWindow: true,
      editor: 'code',
      hotkey: 'Ctrl+Alt+P',
      startWithWindows: false,
      startMinimized: false,
      closeToTray: true,
    },
  };
  const projects: Project[] = [
    proj('api-invb', 'api-invb', ['node', 'git'], 'bun', [['dev:start', 'bun run dev:start'], ['build', 'bun run build'], ['test', 'bun run test']]),
    proj('bot-escala', 'bot-escala', ['node', 'git'], 'npm', [['start', 'npm start'], ['dev', 'npm run dev']], { needsInstall: true }),
    proj('Lyra', 'Lyra', ['node', 'git'], 'npm', [['dev', 'npm run dev'], ['test', 'npm test']], {
      parts: [{ name: 'controller', path: `${P}\\Lyra\\controller` }, { name: 'server', path: `${P}\\Lyra\\server` }],
      scripts: [
        { name: 'dev', command: 'npm run dev', source: 'npm' },
        { name: 'test', command: 'npm test', source: 'npm' },
        { name: 'controller · start', command: 'npm start', source: 'npm', dir: `${P}\\Lyra\\controller` },
        { name: 'server · start', command: 'npm start', source: 'npm', dir: `${P}\\Lyra\\server` },
        { name: 'server · dev', command: 'npm run dev', source: 'npm', dir: `${P}\\Lyra\\server` },
      ],
    }),
    proj('aula-ebi', 'aula-ebi', ['web', 'git'], null, [], { scripts: [{ name: 'abrir index.html', command: `${P}\\aula-ebi\\index.html`, source: 'browser' }] }),
    proj('minha-cli', 'minha-cli', ['rust', 'git'], null, [['cargo run', 'cargo run'], ['cargo build', 'cargo build --release'], ['cargo test', 'cargo test']]),
    { ...proj('painel', 'painel', [], null, []), path: 'D:\\antigo\\painel', exists: false, source: 'manual' },
    proj('site-invb', 'site-invb', ['node', 'git'], 'npm', [['dev', 'npm run dev'], ['build', 'npm run build'], ['preview', 'npm run preview'], ['lint', 'npm run lint']]),
  ];
  const snap = (): Snapshot => ({
    config: structuredClone(config),
    projects: structuredClone(projects),
    configPath: 'C:\\Users\\voce\\AppData\\Roaming\\LancadorDeProjetos\\config.json',
    warning: null,
    platform: 'windows',
  });
  const changed = () => setTimeout(() => emit('state-changed'), 0);
  const log: unknown[] = [];
  (window as unknown as { __mockLog: unknown[] }).__mockLog = log;

  return async (cmd: string, args: Record<string, any> = {}): Promise<unknown> => {
    log.push([cmd, args]);
    switch (cmd) {
      case 'get_state':
        return snap();
      case 'launch':
        config.recents = [{ path: args.path, at: Date.now() / 1000, command: args.command }, ...config.recents.filter((r) => r.path !== args.path)];
        changed();
        return null;
      case 'save_settings':
        config.settings = args.settings;
        changed();
        return null;
      case 'add_root':
        config.roots.push(args.path);
        changed();
        return null;
      case 'remove_root':
        config.roots = config.roots.filter((r) => r !== args.path);
        changed();
        return null;
      case 'remove_project': {
        const i = projects.findIndex((p) => p.path === args.path);
        if (i >= 0) projects.splice(i, 1);
        changed();
        return null;
      }
      case 'git_info':
        return (args.paths as string[]).map((path, i) => ({
          path,
          branch: i % 3 === 1 ? 'feature/escala' : 'main',
          changes: i % 2 ? 3 : 0,
          remoteUrl: 'git@github.com:voce/' + path.split('\\').pop() + '.git',
          webUrl: 'https://github.com/voce/' + path.split('\\').pop(),
        }));
      case 'update_meta':
        config.projects[args.path] = args.meta;
        if (args.meta.group && !config.groups.includes(args.meta.group)) config.groups.push(args.meta.group);
        changed();
        return null;
      case 'save_profile': {
        const pr = args.profile;
        if (!pr.id) pr.id = 'p' + Date.now();
        const i = config.profiles.findIndex((x) => x.id === pr.id);
        if (i >= 0) config.profiles[i] = pr;
        else config.profiles.push(pr);
        changed();
        return pr.id;
      }
      case 'running_status':
        return [
          { path: `${P}\\site-invb`, processes: [{ pid: 1, name: 'node.exe' }], shells: 1, ports: [5173] },
          { path: `${P}\\api-invb`, processes: [{ pid: 2, name: 'bun.exe' }], shells: 1, ports: [3000, 9229] },
        ];
      case 'clear_recents':
        config.recents = [];
        changed();
        return null;
      default:
        changed();
        return null;
    }
  };
}
