//! Branch atual, alterações não commitadas e link do repositório.

use crate::launch::hidden_command;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct GitInfo {
    pub path: String,
    pub branch: Option<String>,
    /// Quantidade de arquivos alterados (None = git indisponível).
    pub changes: Option<u32>,
    pub remote_url: Option<String>,
    /// Endereço web do repositório (GitHub, GitLab...).
    pub web_url: Option<String>,
}

/// Pasta `.git` real (aceita worktree/submódulo, onde `.git` é um arquivo `gitdir: ...`).
fn git_dir(repo: &Path) -> Option<PathBuf> {
    let g = repo.join(".git");
    if g.is_dir() {
        return Some(g);
    }
    let text = fs::read_to_string(&g).ok()?;
    let rel = text.trim().strip_prefix("gitdir:")?.trim();
    let p = Path::new(rel);
    Some(if p.is_absolute() { p.to_path_buf() } else { repo.join(p) })
}

pub fn branch(repo: &Path) -> Option<String> {
    let head = fs::read_to_string(git_dir(repo)?.join("HEAD")).ok()?;
    let head = head.trim();
    if let Some(r) = head.strip_prefix("ref:") {
        let r = r.trim();
        Some(r.strip_prefix("refs/heads/").unwrap_or(r).to_string())
    } else if head.len() >= 7 {
        Some(format!("{} (destacado)", &head[..7]))
    } else {
        None
    }
}

/// URL do remote "origin" (ou do primeiro remote) lida do `.git/config`.
pub fn remote_url(repo: &Path) -> Option<String> {
    let dir = git_dir(repo)?;
    // Worktrees guardam a config no repositório principal (commondir).
    let common = fs::read_to_string(dir.join("commondir"))
        .ok()
        .map(|c| dir.join(c.trim()))
        .unwrap_or(dir);
    let text = fs::read_to_string(common.join("config")).ok()?;
    let mut current: Option<String> = None;
    let mut first: Option<String> = None;
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with('[') {
            current = l
                .strip_prefix("[remote \"")
                .and_then(|r| r.strip_suffix("\"]"))
                .map(String::from);
            continue;
        }
        if let (Some(name), Some(v)) = (&current, l.strip_prefix("url")) {
            let v = v.trim_start();
            if let Some(url) = v.strip_prefix('=') {
                let url = url.trim().to_string();
                if name == "origin" {
                    return Some(url);
                }
                first.get_or_insert(url);
            }
        }
    }
    first
}

/// `git@github.com:a/b.git` ou `https://github.com/a/b.git` → `https://github.com/a/b`.
pub fn web_url(remote: &str) -> Option<String> {
    let r = remote.trim();
    let (host, path) = if let Some(rest) = r.strip_prefix("git@") {
        let (h, p) = rest.split_once(':')?;
        (h.to_string(), p.to_string())
    } else if let Some(rest) = r.strip_prefix("ssh://") {
        let rest = rest.split_once('@').map(|x| x.1).unwrap_or(rest);
        let (h, p) = rest.split_once('/')?;
        (h.split(':').next()?.to_string(), p.to_string())
    } else if let Some(rest) = r.strip_prefix("https://").or_else(|| r.strip_prefix("http://")) {
        let rest = rest.split_once('@').map(|x| x.1).unwrap_or(rest);
        let (h, p) = rest.split_once('/')?;
        (h.to_string(), p.to_string())
    } else {
        return None;
    };
    let path = path.trim_end_matches('/').trim_end_matches(".git");
    if host.is_empty() || path.is_empty() {
        return None;
    }
    Some(format!("https://{host}/{path}"))
}

fn changes(repo: &Path) -> Option<u32> {
    let out = hidden_command("git")
        .args(["--no-optional-locks", "status", "--porcelain"])
        .current_dir(repo)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).lines().filter(|l| !l.trim().is_empty()).count() as u32)
}

pub fn info(repo: &Path) -> GitInfo {
    let remote = remote_url(repo);
    GitInfo {
        path: repo.display().to_string(),
        branch: branch(repo),
        changes: changes(repo),
        web_url: remote.as_deref().and_then(web_url),
        remote_url: remote,
    }
}

/// Lê vários repositórios em paralelo (git status pode demorar em repositórios grandes).
pub fn info_many(paths: Vec<String>) -> Vec<GitInfo> {
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(2, 8);
    let chunk = paths.len().div_ceil(threads).max(1);
    std::thread::scope(|s| {
        let handles: Vec<_> = paths
            .chunks(chunk)
            .map(|c| {
                s.spawn(move || {
                    c.iter()
                        .map(|p| {
                            let mut i = info(Path::new(p));
                            i.path = p.clone();
                            i
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        assert_eq!(web_url("git@github.com:allan/lyra.git").unwrap(), "https://github.com/allan/lyra");
        assert_eq!(web_url("https://github.com/allan/lyra.git").unwrap(), "https://github.com/allan/lyra");
        assert_eq!(web_url("https://token@github.com/allan/lyra").unwrap(), "https://github.com/allan/lyra");
        assert_eq!(web_url("ssh://git@gitlab.com:22/g/p.git").unwrap(), "https://gitlab.com/g/p");
        assert!(web_url("/local/repo").is_none());
    }

    #[test]
    fn reads_real_repo() {
        let d = tempfile::tempdir().unwrap();
        let ok = hidden_command("git").args(["init", "-q", "-b", "principal"]).current_dir(d.path()).status();
        if !ok.map(|s| s.success()).unwrap_or(false) {
            return; // git não instalado
        }
        hidden_command("git")
            .args(["remote", "add", "origin", "git@github.com:a/b.git"])
            .current_dir(d.path())
            .status()
            .unwrap();
        fs::write(d.path().join("x.txt"), "1").unwrap();
        let i = info(d.path());
        assert_eq!(i.branch.as_deref(), Some("principal"));
        assert_eq!(i.changes, Some(1));
        assert_eq!(i.web_url.as_deref(), Some("https://github.com/a/b"));
        let many = info_many(vec![d.path().display().to_string(), "/nao/existe".into()]);
        assert_eq!(many.len(), 2);
        assert_eq!(many[1].branch, None);
    }
}
