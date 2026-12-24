//! O que cada janela do editor guarda sozinha na pasta de dados.
//!
//! Cada janela aberta tem o próprio autosave (`autosave.excalidraw`,
//! `autosave-2.excalidraw`...), reservado com uma trava que o sistema solta
//! quando o processo termina, mesmo numa queda. Assim uma janela nunca grava
//! por cima do desenho não salvo da outra. As preferências ficam à parte, em
//! `preferencias.json`, e valem para todas.

use crate::edit;
use crate::model::SceneFile;
use serde_json::{Map, Value};
use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};

/// Janelas com autosave próprio ao mesmo tempo.
const MAX_SLOTS: usize = 99;

/// O autosave reservado por esta janela.
pub struct Slot {
    pub path: PathBuf,
    /// Segura a reserva enquanto a janela existir.
    _lock: Option<File>,
    /// Não é o autosave principal: some ao fechar se não guarda nada.
    pub extra: bool,
    /// Outros autosaves com desenho não salvo e sem janela aberta.
    pub others_unsaved: usize,
}

/// O autosave tem um desenho com alterações que não estão em arquivo nenhum.
pub fn has_unsaved_work(f: &SceneFile) -> bool {
    !f.elements.is_empty()
        && f.app_state.get("rustdrawDirty").and_then(|v| v.as_bool()) == Some(true)
}

fn slot_path(dir: &Path, n: usize) -> PathBuf {
    dir.join(match n {
        1 => "autosave.excalidraw".to_string(),
        _ => format!("autosave-{n}.excalidraw"),
    })
}

fn open_lock(p: &Path) -> std::io::Result<File> {
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(p)
}

/// Reserva um autosave de `dir` para esta janela: de preferência um com
/// trabalho não salvo que ficou sem janela, senão o primeiro livre.
pub fn claim(dir: &Path) -> Option<Slot> {
    std::fs::create_dir_all(dir).ok()?;
    let mut free: Vec<(usize, PathBuf, Option<File>)> = vec![];
    for n in 1..=MAX_SLOTS {
        let path = slot_path(dir, n);
        if !free.is_empty() && !path.exists() {
            continue;
        }
        let lock = open_lock(&path.with_extension("lock"));
        match lock.map(|f| (f.try_lock(), f)) {
            Ok((Ok(()), f)) => free.push((n, path, Some(f))),
            Ok((Err(TryLockError::WouldBlock), _)) => {}
            // disco sem travas: fica como era, com um autosave só
            Ok((Err(TryLockError::Error(_)), _)) | Err(_) => {
                if n == 1 {
                    free.push((n, path, None));
                    break;
                }
            }
        }
    }
    // com um candidato só não é preciso ler o arquivo para escolher
    let unsaved: Vec<bool> = match free.len() {
        0 | 1 => vec![false; free.len()],
        _ => free
            .iter()
            .map(|(_, p, _)| {
                std::fs::read_to_string(p)
                    .ok()
                    .and_then(|t| SceneFile::parse(&t).ok())
                    .is_some_and(|f| has_unsaved_work(&f))
            })
            .collect(),
    };
    let pick = unsaved.iter().position(|u| *u);
    let others_unsaved = unsaved.iter().filter(|u| **u).count() - pick.is_some() as usize;
    let i = pick.unwrap_or(0);
    // as outras reservas são soltas aqui
    let (n, path, lock) = (i < free.len()).then(|| free.swap_remove(i))?;
    Some(Slot {
        path,
        _lock: lock,
        extra: n > 1,
        others_unsaved,
    })
}

/// Lê as preferências; `None` se ainda não existem ou não dá para entender.
pub fn read_prefs(p: &Path) -> Option<Map<String, Value>> {
    serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()
}

/// Troca só os campos de `changes`: os que outra janela mudou continuam.
pub fn update_prefs(p: &Path, changes: Map<String, Value>) -> Result<(), String> {
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // sem a trava ainda vale gravar; ela só evita que duas janelas se cruzem
    let lock = open_lock(&p.with_extension("lock"));
    if let Ok(f) = &lock {
        let _ = f.lock();
    }
    let mut all = read_prefs(p).unwrap_or_default();
    all.extend(changes);
    let json = serde_json::to_string_pretty(&all).map_err(|e| e.to_string())?;
    // tem a chave do endereço MCP
    edit::write_private(p, json.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Element, Style, new_id};
    use serde_json::json;

    fn tmp_dir() -> PathBuf {
        let d = std::env::temp_dir().join(format!("rustdraw-sessao-{}", new_id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn save(p: &Path, dirty: bool) {
        let r = Element::new("rectangle", 0.0, 0.0, &Style::default());
        let mut f = SceneFile::new(vec![r], "#ffffff", false);
        f.app_state["rustdrawDirty"] = json!(dirty);
        std::fs::write(p, f.to_json()).unwrap();
    }

    #[test]
    fn each_window_gets_its_own_autosave() {
        let dir = tmp_dir();
        let a = claim(&dir).unwrap();
        let b = claim(&dir).unwrap();
        assert_eq!(a.path, dir.join("autosave.excalidraw"));
        assert_eq!(b.path, dir.join("autosave-2.excalidraw"));
        assert!(!a.extra && b.extra);
        // fechada a primeira, o lugar dela volta a valer
        drop(a);
        assert_eq!(claim(&dir).unwrap().path, dir.join("autosave.excalidraw"));
        drop(b);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn unsaved_work_left_by_a_closed_window_is_found_again() {
        let dir = tmp_dir();
        save(&dir.join("autosave.excalidraw"), false);
        save(&dir.join("autosave-2.excalidraw"), true);
        save(&dir.join("autosave-3.excalidraw"), true);
        let a = claim(&dir).unwrap();
        assert_eq!(a.path, dir.join("autosave-2.excalidraw"));
        assert_eq!(a.others_unsaved, 1);
        let b = claim(&dir).unwrap();
        assert_eq!(b.path, dir.join("autosave-3.excalidraw"));
        assert_eq!(b.others_unsaved, 0, "o de uma janela aberta não conta");
        let c = claim(&dir).unwrap();
        assert_eq!(c.path, dir.join("autosave.excalidraw"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn preferences_keep_what_another_window_changed() {
        let dir = tmp_dir();
        let p = dir.join("preferencias.json");
        let map = |v: Value| v.as_object().unwrap().clone();
        update_prefs(&p, map(json!({"theme": "light", "rustdrawMcpToken": "a"}))).unwrap();
        update_prefs(&p, map(json!({"rustdrawMcpToken": "b"}))).unwrap();
        update_prefs(&p, map(json!({"theme": "dark"}))).unwrap();
        assert_eq!(
            read_prefs(&p).unwrap(),
            map(json!({"theme": "dark", "rustdrawMcpToken": "b"}))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
