//! Iniciar com o Windows: valor em HKCU\...\Run (só para este usuário, sem administrador).

#[cfg(windows)]
mod imp {
    use windows_registry::{Type, CURRENT_USER};

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    pub const NAME: &str = "Lançador de projetos";

    pub fn command_line() -> Result<String, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        // Aspas: a pasta de instalação tem espaços.
        Ok(format!("\"{}\" --minimized", exe.display()))
    }

    pub fn set(on: bool) -> Result<(), String> {
        let key = CURRENT_USER.create(RUN).map_err(|e| e.to_string())?;
        if on {
            key.set_string(NAME, command_line()?).map_err(|e| e.to_string())?;
            // Se foi desativado pelo Gerenciador de Tarefas, reativa.
            if let Ok(k) = CURRENT_USER.options().write().open(APPROVED) {
                let _ = k.set_bytes(NAME, Type::Bytes, &[2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            }
        } else {
            let _ = key.remove_value(NAME);
            if let Ok(k) = CURRENT_USER.options().write().open(APPROVED) {
                let _ = k.remove_value(NAME);
            }
        }
        Ok(())
    }

    #[allow(dead_code)] // usado nos testes
    pub fn current() -> Option<String> {
        CURRENT_USER.open(RUN).ok()?.get_string(NAME).ok()
    }
}

#[cfg(windows)]
#[allow(unused_imports)]
pub use imp::{current, set};

#[cfg(not(windows))]
pub fn set(_on: bool) -> Result<(), String> {
    Ok(())
}

#[cfg(not(windows))]
#[allow(dead_code)]
pub fn current() -> Option<String> {
    None
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn writes_and_removes_run_value() {
        let before = super::current();
        super::set(true).unwrap();
        let v = super::current().unwrap();
        assert!(v.starts_with('"') && v.ends_with("\" --minimized"), "{v}");
        super::set(false).unwrap();
        assert!(super::current().is_none());
        if before.is_some() {
            super::set(true).unwrap();
        }
    }
}
