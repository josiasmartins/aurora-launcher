//! Detalhes do jogo (sinopse, gênero, ano, desenvolvedora...), buscados sem chave de acesso:
//! Wikipédia (texto) e Wikidata (dados estruturados). Guardados em `data/details/{id}.json`.
use crate::paths;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct Details {
    /// Título do artigo encontrado.
    pub title: String,
    /// Sinopse (resumo da Wikipédia).
    pub synopsis: String,
    pub genres: Vec<String>,
    pub developers: Vec<String>,
    pub publishers: Vec<String>,
    /// Ano do primeiro lançamento.
    pub year: Option<i32>,
    /// Endereço do artigo, para quem quiser ler mais.
    pub url: String,
    /// Idioma do texto ("pt" ou "en").
    pub lang: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DState {
    Loading,
    Ready(Details),
    NotFound,
    Offline,
}

pub type Shared = Arc<Mutex<HashMap<String, DState>>>;

pub fn file(id: &str) -> PathBuf {
    paths::data_dir().join("details").join(format!("{id}.json"))
}

pub fn load_cached(id: &str) -> Option<Details> {
    let d: Details = serde_json::from_str(&std::fs::read_to_string(file(id)).ok()?).ok()?;
    (!d.synopsis.is_empty()).then_some(d)
}

fn save(id: &str, d: &Details) {
    let p = file(id);
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(p, serde_json::to_string_pretty(d).unwrap_or_default());
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(8))
        .timeout(Duration::from_secs(20))
        .user_agent("Aurora-Launcher/1.0")
        .build()
}

fn get_json(ag: &ureq::Agent, url: &str) -> Result<serde_json::Value, bool> {
    // uma segunda tentativa: a Wikipédia e o Wikidata às vezes falham uma vez e respondem na seguinte
    let mut last = false;
    for attempt in 0..2 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(400));
        }
        match ag.get(url).call() {
            Ok(r) => match r.into_json() {
                Ok(v) => return Ok(v),
                Err(_) => last = false,
            },
            Err(ureq::Error::Status(404, _)) => return Err(false),
            Err(ureq::Error::Status(..)) => last = false,
            Err(_) => last = true, // sem rede
        }
    }
    Err(last)
}

/// Palavra que ajuda a achar o artigo do jogo (e não o filme, o livro...) em cada idioma.
fn search_hint(lang: &str) -> &'static str {
    if lang == "pt" {
        "jogo eletrônico"
    } else {
        "video game"
    }
}

/// Tira "(video game)", "(jogo eletrônico)" e afins do título de um artigo.
pub fn strip_disambiguation(t: &str) -> String {
    match t.rfind(" (") {
        Some(i) if t.ends_with(')') => t[..i].to_string(),
        _ => t.to_string(),
    }
}

/// Artigo da lista de resultados que é do jogo: o título bate com o do jogo.
pub fn pick_article(results: &[(String, String)], game_title: &str) -> Option<String> {
    let names: Vec<String> = results.iter().map(|(t, _)| strip_disambiguation(t)).collect();
    let idx = crate::covers::build_index(names);
    let hit = crate::covers::best_match(&[game_title], &idx)?;
    // o primeiro resultado com esse nome que fale de jogo
    results
        .iter()
        .find(|(t, snip)| {
            strip_disambiguation(t) == hit.name && {
                let s = snip.to_lowercase();
                let tl = t.to_lowercase();
                s.contains("game") || s.contains("jogo") || tl.contains("game") || tl.contains("jogo")
            }
        })
        .or_else(|| results.iter().find(|(t, _)| strip_disambiguation(t) == hit.name))
        .map(|(t, _)| t.clone())
}

fn strip_tags(s: &str) -> String {
    let mut o = String::new();
    let mut inside = false;
    for c in s.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => o.push(c),
            _ => {}
        }
    }
    o.replace("&quot;", "\"").replace("&amp;", "&").replace("&#039;", "'")
}

fn search(ag: &ureq::Agent, lang: &str, title: &str) -> Result<Vec<(String, String)>, bool> {
    let q = format!("{title} {}", search_hint(lang));
    let url = format!(
        "https://{lang}.wikipedia.org/w/api.php?action=query&list=search&srsearch={}&srlimit=6&format=json",
        crate::covers::pct(&q)
    );
    let v = get_json(ag, &url)?;
    Ok(v["query"]["search"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or(&[])
        .iter()
        .filter_map(|r| {
            Some((
                r["title"].as_str()?.to_string(),
                strip_tags(r["snippet"].as_str().unwrap_or("")),
            ))
        })
        .collect())
}

/// Lê as reivindicações do Wikidata: identificadores de gênero, desenvolvedora, publicadora e o ano.
pub fn parse_claims(entity: &serde_json::Value) -> (Vec<String>, Vec<String>, Vec<String>, Option<i32>) {
    let claims = &entity["claims"];
    let ids = |p: &str| -> Vec<String> {
        claims[p]
            .as_array()
            .map(|a| a.as_slice())
            .unwrap_or(&[])
            .iter()
            .filter_map(|c| {
                c["mainsnak"]["datavalue"]["value"]["id"]
                    .as_str()
                    .map(|s| s.to_string())
            })
            .collect()
    };
    let year = claims["P577"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or(&[])
        .iter()
        .filter_map(|c| c["mainsnak"]["datavalue"]["value"]["time"].as_str())
        .filter_map(|t| t.trim_start_matches('+').get(..4)?.parse::<i32>().ok())
        .min();
    (ids("P136"), ids("P178"), ids("P123"), year)
}

fn wikidata(ag: &ureq::Agent, lang: &str, page: &str) -> (Vec<String>, Vec<String>, Vec<String>, Option<i32>) {
    let none = (vec![], vec![], vec![], None);
    let url = format!(
        "https://{lang}.wikipedia.org/w/api.php?action=query&prop=pageprops&ppprop=wikibase_item&titles={}&format=json",
        crate::covers::pct(page)
    );
    let Ok(v) = get_json(ag, &url) else { return none };
    let Some(qid) = v["query"]["pages"]
        .as_object()
        .and_then(|m| m.values().next())
        .and_then(|p| p["pageprops"]["wikibase_item"].as_str())
        .map(|s| s.to_string())
    else {
        return none;
    };
    let Ok(e) = get_json(
        ag,
        &format!("https://www.wikidata.org/w/api.php?action=wbgetentities&ids={qid}&props=claims&format=json"),
    ) else {
        return none;
    };
    let (g, d, p, y) = parse_claims(&e["entities"][&qid]);
    let all: Vec<String> = g.iter().chain(&d).chain(&p).cloned().collect();
    if all.is_empty() {
        return (g, d, p, y);
    }
    let mut labels: HashMap<String, String> = HashMap::new();
    for chunk in all.chunks(40) {
        let url = format!(
            "https://www.wikidata.org/w/api.php?action=wbgetentities&ids={}&props=labels&languages=pt|en&format=json",
            chunk.join("|")
        );
        if let Ok(v) = get_json(ag, &url) {
            if let Some(m) = v["entities"].as_object() {
                for (id, ent) in m {
                    let l = ent["labels"]["pt"]["value"]
                        .as_str()
                        .or_else(|| ent["labels"]["en"]["value"].as_str());
                    if let Some(l) = l {
                        labels.insert(id.clone(), l.to_string());
                    }
                }
            }
        }
    }
    let map = |v: Vec<String>| -> Vec<String> {
        let mut out: Vec<String> = vec![];
        for id in v {
            if let Some(l) = labels.get(&id) {
                if !out.contains(l) {
                    out.push(l.clone());
                }
            }
        }
        out
    };
    (map(g), map(d), map(p), y)
}

/// Busca os detalhes de um jogo. `Err(true)` = sem rede; `Err(false)` = não achei.
pub fn fetch(title: &str) -> Result<Details, bool> {
    let ag = agent();
    let mut offline = false;
    for lang in ["pt", "en"] {
        let results = match search(&ag, lang, title) {
            Ok(r) => r,
            Err(o) => {
                offline |= o;
                continue;
            }
        };
        let Some(page) = pick_article(&results, title) else {
            continue;
        };
        let sum = match get_json(
            &ag,
            &format!(
                "https://{lang}.wikipedia.org/api/rest_v1/page/summary/{}",
                crate::covers::pct(&page.replace(' ', "_"))
            ),
        ) {
            Ok(s) => s,
            Err(o) => {
                offline |= o;
                continue;
            }
        };
        let synopsis = sum["extract"].as_str().unwrap_or("").trim().to_string();
        if synopsis.is_empty() {
            continue;
        }
        let (genres, developers, publishers, year) = wikidata(&ag, lang, &page);
        return Ok(Details {
            title: sum["title"].as_str().unwrap_or(&page).to_string(),
            synopsis,
            genres,
            developers,
            publishers,
            year,
            url: sum["content_urls"]["desktop"]["page"]
                .as_str()
                .unwrap_or("")
                .to_string(),
            lang: lang.to_string(),
        });
    }
    Err(offline)
}

/// Pede os detalhes de um jogo em segundo plano (usa o arquivo guardado, se houver).
pub fn request(shared: &Shared, ctx: &egui::Context, id: &str, title: &str) {
    {
        let mut m = shared.lock().unwrap_or_else(|e| e.into_inner());
        match m.get(id) {
            Some(DState::Loading) | Some(DState::Ready(_)) => return,
            _ => {}
        }
        if let Some(d) = load_cached(id) {
            m.insert(id.to_string(), DState::Ready(d));
            return;
        }
        m.insert(id.to_string(), DState::Loading);
    }
    let (shared, ctx, id, title) = (shared.clone(), ctx.clone(), id.to_string(), title.to_string());
    std::thread::spawn(move || {
        paths::dbg(&format!("detalhes: buscando {title}"));
        let st = match fetch(&title) {
            Ok(d) => {
                save(&id, &d);
                DState::Ready(d)
            }
            Err(true) => DState::Offline,
            Err(false) => DState::NotFound,
        };
        shared.lock().unwrap_or_else(|e| e.into_inner()).insert(id, st);
        ctx.request_repaint();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disambiguation_suffix_is_removed() {
        assert_eq!(strip_disambiguation("God of War III"), "God of War III");
        assert_eq!(strip_disambiguation("Resident Evil 4 (video game)"), "Resident Evil 4");
        assert_eq!(strip_disambiguation("Heroes (jogo eletrônico)"), "Heroes");
    }

    #[test]
    fn the_article_about_the_game_is_picked_not_the_film() {
        let r = vec![
            ("Resident Evil 4 (film)".to_string(), "a film".to_string()),
            (
                "Resident Evil 4".to_string(),
                "is a 2005 survival horror video game".to_string(),
            ),
            ("Resident Evil".to_string(), "a franchise".to_string()),
        ];
        assert_eq!(pick_article(&r, "Resident Evil 4").as_deref(), Some("Resident Evil 4"));
        assert_eq!(pick_article(&r, "Um Jogo Que Nao Existe Xyz"), None);
    }

    #[test]
    fn the_wikidata_claims_give_ids_and_the_earliest_year() {
        let e: serde_json::Value = serde_json::from_str(
            r#"{"claims":{
              "P136":[{"mainsnak":{"datavalue":{"value":{"id":"Q1"}}}},{"mainsnak":{"datavalue":{"value":{"id":"Q2"}}}}],
              "P178":[{"mainsnak":{"datavalue":{"value":{"id":"Q3"}}}}],
              "P123":[{"mainsnak":{"datavalue":{"value":{"id":"Q4"}}}}],
              "P577":[{"mainsnak":{"datavalue":{"value":{"time":"+2010-03-16T00:00:00Z"}}}},
                      {"mainsnak":{"datavalue":{"value":{"time":"+2009-12-01T00:00:00Z"}}}}]}}"#,
        )
        .unwrap();
        let (g, d, p, y) = parse_claims(&e);
        assert_eq!(g, ["Q1", "Q2"]);
        assert_eq!(d, ["Q3"]);
        assert_eq!(p, ["Q4"]);
        assert_eq!(y, Some(2009));
    }

    #[test]
    fn search_snippets_lose_their_html() {
        assert_eq!(
            strip_tags("a <span class=\"x\">video game</span> &amp; more"),
            "a video game & more"
        );
    }

    /// Rede real (sem chave): três jogos conhecidos.
    #[test]
    #[ignore]
    fn real_details_for_known_games() {
        for (t, dev) in [
            ("God of War III", "Santa Monica"),
            ("Resident Evil 4", "Capcom"),
            ("Call of Duty: Black Ops III", "Treyarch"),
        ] {
            let d = fetch(t).unwrap_or_else(|o| panic!("{t}: offline={o}"));
            println!(
                "{t} -> {} [{}] ano={:?} gen={:?} dev={:?} pub={:?}\n   {}",
                d.title,
                d.lang,
                d.year,
                d.genres,
                d.developers,
                d.publishers,
                &d.synopsis.chars().take(160).collect::<String>()
            );
            assert!(d.synopsis.len() > 80, "{t}");
            assert!(
                d.developers.iter().any(|x| x.contains(dev)) || d.synopsis.contains(dev),
                "{t}: desenvolvedora {dev} em {:?}",
                d.developers
            );
        }
    }
}
