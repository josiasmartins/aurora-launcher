//! Avisos de versões estáveis novas: dos emuladores instalados e do próprio Aurora.
use crate::store::{self, Release, PKGS};
use std::collections::HashMap;

pub const APP_ID: &str = "aurora";
pub const APP_REPO: &str = "josiasmartins/aurora-launcher";
/// Projetos que publicam compilações contínuas (quase diárias), sem versão estável: não geram aviso.
const ROLLING: &[&str] = &["rpcs3", "xenia", "duckstation", "vita3k"];

#[derive(Clone)]
pub struct Update {
    pub id: String,
    pub name: String,
    pub tag: String,
    /// Instalado pela Loja: o Aurora consegue atualizar.
    pub managed: bool,
}

/// "v1.2.3" -> [1, 2, 3]
fn numbers(v: &str) -> Vec<u64> {
    v.split(|c: char| !c.is_ascii_digit())
        .filter_map(|p| p.parse().ok())
        .collect()
}

pub fn newer(latest: &str, current: &str) -> bool {
    numbers(latest) > numbers(current)
}

fn latest(id: &str, cache: &HashMap<String, Release>) -> Option<String> {
    if let Some(r) = cache.get(id) {
        return Some(r.tag.clone());
    }
    let p = PKGS.iter().find(|p| p.id == id)?;
    let r = store::fetch_release(p).ok()?;
    store::save_cache(id, &r);
    Some(r.tag)
}

/// `installed`: (id, instalado pela Loja). `known`: versão instalada (ou a vista na primeira checagem).
/// Devolve os avisos e as versões de referência que ainda não existiam. Bloqueia (usar em thread).
pub fn check(installed: &[(String, bool)], known: &HashMap<String, String>) -> (Vec<Update>, Vec<(String, String)>) {
    let cache = store::load_cache();
    let (mut ups, mut base) = (vec![], vec![]);
    for (id, managed) in installed {
        if ROLLING.contains(&id.as_str()) {
            continue;
        }
        let Some(p) = PKGS.iter().find(|p| p.id == id) else {
            continue;
        };
        let Some(tag) = latest(id, &cache) else { continue };
        match known.get(id) {
            None => base.push((id.clone(), tag)),
            Some(k) if newer(&tag, k) => ups.push(Update {
                id: id.clone(),
                name: p.name.to_string(),
                tag,
                managed: *managed,
            }),
            _ => {}
        }
    }
    // AURORA_UPDATE_API (só em testes) troca o GitHub por um servidor local
    let app_tag = if std::env::var_os("AURORA_UPDATE_API").is_some() {
        crate::selfupdate::fetch_latest().ok().map(|r| r.tag)
    } else {
        store::github_latest_tag(APP_REPO)
    };
    if let Some(tag) = app_tag {
        let dismissed = known.get(APP_ID).map_or(env!("CARGO_PKG_VERSION"), String::as_str);
        if newer(&tag, env!("CARGO_PKG_VERSION")) && newer(&tag, dismissed) {
            ups.push(Update {
                id: APP_ID.into(),
                name: "Aurora".into(),
                tag,
                managed: false,
            });
        }
    }
    (ups, base)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions() {
        assert!(newer("v2.8.3", "v2.8.2"));
        assert!(newer("2609b", "2512"));
        assert!(!newer("v1.0.0", "1.0.0"));
        assert!(newer("v1.10.0", "v1.9.9"));
    }
}
