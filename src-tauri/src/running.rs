//! O que está rodando em cada projeto e em qual porta.
//!
//! Um processo pertence ao projeto quando a pasta de trabalho dele está dentro da pasta do
//! projeto, ou quando descende de um processo assim. Processos do editor (servidores de
//! linguagem do VS Code/Cursor) ficam de fora, a não ser que venham de um terminal.

use crate::config::path_key;
use serde::Serialize;
use std::collections::{BTreeSet, HashMap};

#[derive(Debug, Clone)]
pub struct Proc {
    pub pid: u32,
    pub parent: Option<u32>,
    pub name: String,
    pub cwd: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProcInfo {
    pub pid: u32,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Running {
    pub path: String,
    /// Processos que não são terminais (node, bun, cargo...).
    pub processes: Vec<ProcInfo>,
    /// Quantos terminais estão abertos na pasta.
    pub shells: u32,
    pub ports: Vec<u16>,
}

impl Running {
    pub fn is_running(&self) -> bool {
        !self.processes.is_empty() || !self.ports.is_empty()
    }
}

const SHELLS: &[&str] = &["powershell", "pwsh", "cmd", "bash", "sh", "zsh", "fish", "nu", "wsl"];
const EDITORS: &[&str] = &["code", "cursor", "code - insiders", "windsurf", "zed", "devenv", "idea64", "webstorm64"];
const IGNORED: &[&str] = &[
    "conhost", "openconsole", "windowsterminal", "wt", "explorer", "git", "lancador-projetos",
    "msedgewebview2", "searchprotocolhost", "searchfilterhost",
];

fn base_name(name: &str) -> String {
    let n = name.to_lowercase();
    n.strip_suffix(".exe").unwrap_or(&n).to_string()
}

fn is_shell(name: &str) -> bool {
    SHELLS.contains(&base_name(name).as_str())
}

/// Projeto cuja pasta contém `cwd` (o mais específico).
fn owner<'a>(cwd: &str, projects: &'a [(String, String)]) -> Option<&'a str> {
    let k = path_key(cwd);
    let sep = if cfg!(windows) { '\\' } else { '/' };
    projects
        .iter()
        .filter(|(_, pk)| k == *pk || (k.starts_with(pk.as_str()) && k[pk.len()..].starts_with(sep)))
        .max_by_key(|(_, pk)| pk.len())
        .map(|(p, _)| p.as_str())
}

/// Calcula o estado de cada projeto. `listening` = (pid, porta) de sockets TCP em escuta.
pub fn compute(procs: &[Proc], listening: &[(u32, u16)], projects: &[String], own_pid: u32) -> Vec<Running> {
    let keyed: Vec<(String, String)> = projects.iter().map(|p| (p.clone(), path_key(p))).collect();
    let by_pid: HashMap<u32, &Proc> = procs.iter().map(|p| (p.pid, p)).collect();

    // Processo vem do editor sem passar por um terminal?
    let from_editor = |p: &Proc| -> bool {
        if is_shell(&p.name) {
            return false; // terminal integrado do editor conta
        }
        let mut cur = p.parent;
        let mut guard = 0;
        while let (Some(pid), true) = (cur, guard < 64) {
            guard += 1;
            let Some(pp) = by_pid.get(&pid) else { return false };
            let b = base_name(&pp.name);
            if SHELLS.contains(&b.as_str()) {
                return false;
            }
            if EDITORS.contains(&b.as_str()) {
                return true;
            }
            cur = pp.parent;
        }
        false
    };
    // 1) dono direto pela pasta de trabalho
    let mut owner_of: HashMap<u32, String> = HashMap::new();
    for p in procs {
        if p.pid == own_pid {
            continue;
        }
        let b = base_name(&p.name);
        if IGNORED.contains(&b.as_str()) || EDITORS.contains(&b.as_str()) {
            continue;
        }
        if let Some(o) = p.cwd.as_deref().and_then(|c| owner(c, &keyed)) {
            if !from_editor(p) {
                owner_of.insert(p.pid, o.to_string());
            }
        }
    }
    // 2) descendentes herdam o dono do ancestral mais próximo
    let direct = owner_of.clone();
    for p in procs {
        if owner_of.contains_key(&p.pid) || p.pid == own_pid {
            continue;
        }
        let b = base_name(&p.name);
        if IGNORED.contains(&b.as_str()) || EDITORS.contains(&b.as_str()) {
            continue;
        }
        let mut cur = p.parent;
        let mut guard = 0;
        while let (Some(pid), true) = (cur, guard < 64) {
            guard += 1;
            if let Some(o) = direct.get(&pid) {
                owner_of.insert(p.pid, o.clone());
                break;
            }
            cur = by_pid.get(&pid).and_then(|pp| pp.parent);
        }
    }

    let mut out: Vec<Running> = vec![];
    let mut idx: HashMap<String, usize> = HashMap::new();
    let mut entry = |path: &str, out: &mut Vec<Running>| -> usize {
        *idx.entry(path.to_string()).or_insert_with(|| {
            out.push(Running { path: path.to_string(), processes: vec![], shells: 0, ports: vec![] });
            out.len() - 1
        })
    };
    for p in procs {
        let Some(o) = owner_of.get(&p.pid) else { continue };
        let i = entry(o, &mut out);
        if is_shell(&p.name) {
            // Só conta o terminal "de cima" (não os cmd /c que o npm abre).
            let parent_is_proj = p.parent.and_then(|pp| owner_of.get(&pp)).is_some_and(|po| po == o);
            if !parent_is_proj {
                out[i].shells += 1;
            }
        } else {
            out[i].processes.push(ProcInfo { pid: p.pid, name: p.name.clone() });
        }
    }
    let mut ports: HashMap<String, BTreeSet<u16>> = HashMap::new();
    for (pid, port) in listening {
        if let Some(o) = owner_of.get(pid) {
            ports.entry(o.clone()).or_default().insert(*port);
        }
    }
    for (o, set) in ports {
        let i = entry(&o, &mut out);
        out[i].ports = set.into_iter().collect();
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

/// Processos a encerrar para parar um projeto: os de cima de cada árvore que não são terminal.
/// Os terminais ficam abertos, de volta ao prompt.
pub fn stop_roots(procs: &[Proc], running: &Running) -> Vec<u32> {
    let pids: BTreeSet<u32> = running.processes.iter().map(|p| p.pid).collect();
    procs
        .iter()
        .filter(|p| pids.contains(&p.pid))
        .filter(|p| !p.parent.is_some_and(|pp| pids.contains(&pp)))
        .map(|p| p.pid)
        .collect()
}

/// Leitura real do sistema (processos e portas).
pub struct Probe {
    sys: Option<sysinfo::System>,
}

impl Probe {
    pub fn new() -> Self {
        Self { sys: sysinfo::System::new().ok() }
    }

    pub fn snapshot(&mut self) -> (Vec<Proc>, Vec<(u32, u16)>) {
        use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, UpdateKind};
        let Some(sys) = self.sys.as_mut() else { return (vec![], listening_ports()) };
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_cwd(UpdateKind::Always),
        );
        let procs = sys
            .processes()
            .values()
            .map(|p| Proc {
                pid: p.pid().as_u32(),
                parent: p.parent().map(|x| x.as_u32()),
                name: p.name().to_string_lossy().into_owned(),
                cwd: p.cwd().map(|c| c.display().to_string()).filter(|c| !c.is_empty()),
            })
            .collect();
        (procs, listening_ports())
    }
}

fn listening_ports() -> Vec<(u32, u16)> {
    use netstat2::{AddressFamilyFlags, ProtocolFlags, ProtocolSocketInfo, TcpState};
    let af = AddressFamilyFlags::IPV4 | AddressFamilyFlags::IPV6;
    let Ok(list) = netstat2::get_sockets_info(af, ProtocolFlags::TCP) else { return vec![] };
    let mut out = vec![];
    for s in list {
        if let ProtocolSocketInfo::Tcp(t) = &s.protocol_socket_info {
            if t.state == TcpState::Listen {
                for pid in &s.associated_pids {
                    out.push((*pid, t.local_port));
                }
            }
        }
    }
    out.sort();
    out.dedup();
    out
}

/// Encerra a árvore de processos.
pub fn kill_tree(pid: u32, procs: &[Proc]) {
    #[cfg(windows)]
    {
        let _ = procs;
        let _ = crate::launch::hidden_command("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
    #[cfg(not(windows))]
    {
        let mut all = vec![pid];
        let mut i = 0;
        while i < all.len() {
            let cur = all[i];
            all.extend(procs.iter().filter(|p| p.parent == Some(cur)).map(|p| p.pid));
            i += 1;
        }
        for p in all.into_iter().rev() {
            let _ = std::process::Command::new("kill").args(["-9", &p.to_string()]).status();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: u32, parent: Option<u32>, name: &str, cwd: Option<&str>) -> Proc {
        Proc { pid, parent, name: name.into(), cwd: cwd.map(String::from) }
    }

    #[test]
    fn attributes_processes_and_ports() {
        let root = if cfg!(windows) { "C:\\p" } else { "/p" };
        let web = format!("{root}{}web", std::path::MAIN_SEPARATOR);
        let api = format!("{root}{}api", std::path::MAIN_SEPARATOR);
        let sub = format!("{web}{}src", std::path::MAIN_SEPARATOR);
        let procs = vec![
            p(1, None, "WindowsTerminal.exe", None),
            p(10, Some(1), "powershell.exe", Some(&web)),
            p(11, Some(10), "node.exe", Some(&web)),       // npm
            p(12, Some(11), "cmd.exe", Some(&web)),        // cmd /c vite
            p(13, Some(12), "node.exe", Some(&sub)),       // vite
            p(20, Some(1), "pwsh.exe", Some(&api)),        // terminal parado
            p(30, None, "Code.exe", None),
            p(31, Some(30), "rust-analyzer.exe", Some(&api)), // editor: fora
            p(40, Some(30), "powershell.exe", Some(&api)),    // terminal do editor: conta
            p(41, Some(40), "bun.exe", Some(&api)),
            p(50, None, "node.exe", Some("/outra/coisa")),
            p(99, None, "lancador-projetos.exe", Some(&web)),
        ];
        let listening = vec![(13, 5173), (41, 3000), (50, 8080)];
        let r = compute(&procs, &listening, &[web.clone(), api.clone()], 99);
        assert_eq!(r.len(), 2);
        let w = r.iter().find(|x| x.path == web).unwrap();
        assert_eq!(w.shells, 1);
        assert_eq!(w.ports, vec![5173]);
        assert_eq!(w.processes.iter().map(|x| x.pid).collect::<Vec<_>>(), vec![11, 13]);
        let a = r.iter().find(|x| x.path == api).unwrap();
        assert_eq!(a.shells, 2);
        assert_eq!(a.ports, vec![3000]);
        assert_eq!(a.processes.iter().map(|x| x.pid).collect::<Vec<_>>(), vec![41]);
        assert_eq!(stop_roots(&procs, w), vec![11, 13]);
        assert_eq!(stop_roots(&procs, a), vec![41]);
    }

    #[test]
    fn prefix_is_not_owner() {
        let base = if cfg!(windows) { "C:\\p\\web" } else { "/p/web" };
        let other = format!("{base}2");
        let procs = vec![p(1, None, "node", Some(&other))];
        assert!(compute(&procs, &[], &[base.to_string()], 0).is_empty());
    }

    #[test]
    fn live_probe_sees_own_child() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().canonicalize().unwrap();
        #[cfg(windows)]
        let mut child = std::process::Command::new("ping").args(["-n", "30", "127.0.0.1"]).current_dir(&path).spawn().unwrap();
        #[cfg(not(windows))]
        let mut child = std::process::Command::new("sleep").arg("30").current_dir(&path).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(400));
        let mut probe = Probe::new();
        let (procs, _) = probe.snapshot();
        let p = path.display().to_string();
        let p = p.strip_prefix(r"\\?\").unwrap_or(&p).to_string();
        // own_pid = 0 para não excluir o filho do próprio teste
        let r = compute(&procs, &[], &[p.clone()], 0);
        let _ = child.kill();
        assert_eq!(r.len(), 1, "não achou o processo filho em {p}");
        assert!(r[0].processes.iter().any(|x| x.pid == child.id()));
    }

    #[test]
    fn sees_own_listening_port() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let ports = listening_ports();
        assert!(ports.contains(&(std::process::id(), port)), "porta {port} não apareceu");
    }

    #[test]
    fn kill_tree_stops_children() {
        let mut probe = Probe::new();
        #[cfg(windows)]
        let mut child = std::process::Command::new("cmd").args(["/C", "ping -n 60 127.0.0.1 > NUL"]).spawn().unwrap();
        #[cfg(not(windows))]
        let mut child = std::process::Command::new("sh").args(["-c", "sleep 60; true"]).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(800));
        let (procs, _) = probe.snapshot();
        let kids: Vec<u32> = procs.iter().filter(|p| p.parent == Some(child.id())).map(|p| p.pid).collect();
        assert!(!kids.is_empty(), "o filho não abriu um neto");
        kill_tree(child.id(), &procs);
        let _ = child.wait();
        std::thread::sleep(std::time::Duration::from_millis(800));
        let (after, _) = probe.snapshot();
        let alive = |pid: u32| {
            #[cfg(not(windows))]
            {
                // Zumbi (já morto, esperando o pai) conta como encerrado.
                match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
                    Ok(st) => !st.rsplit(')').next().unwrap_or("").trim_start().starts_with('Z'),
                    Err(_) => false,
                }
            }
            #[cfg(windows)]
            after.iter().any(|p| p.pid == pid)
        };
        let _ = &after;
        for k in kids.iter().chain(std::iter::once(&child.id())) {
            assert!(!alive(*k), "processo {k} continua vivo");
        }
    }
}
