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
    /// Plataformas em que o jogo saiu (do Wikidata).
    #[serde(default)]
    pub platforms: Vec<String>,
    /// Versão do formato: arquivos antigos (que podiam ser de outro jogo de mesmo nome) são buscados de novo.
    #[serde(default)]
    pub v: u32,
}

const VERSION: u32 = 2;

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
    (!d.synopsis.is_empty() && d.v == VERSION).then_some(d)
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
        .user_agent("Aurora-Launcher/1.4 (https://github.com/josiasmartins/aurora-launcher)")
        .build()
}

fn get_json(ag: &ureq::Agent, url: &str) -> Result<serde_json::Value, bool> {
    // uma segunda tentativa: a Wikipédia e o Wikidata às vezes falham uma vez e respondem na seguinte
    let mut last = false;
    for attempt in 0..2 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_millis(1500));
        }
        match ag.get(url).call() {
            Ok(r) => match r.into_json() {
                Ok(v) => return Ok(v),
                Err(_) => last = false,
            },
            Err(ureq::Error::Status(404, _)) => return Err(false),
            // limite de pedidos (429) ou falha do servidor: é passageiro, não quer dizer "não existe"
            Err(ureq::Error::Status(code, r)) if code == 429 || code >= 500 => {
                last = true;
                let wait = r
                    .header("retry-after")
                    .and_then(|v| v.trim().parse::<u64>().ok())
                    .unwrap_or(2);
                std::thread::sleep(Duration::from_secs(wait.min(6)));
            }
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

/// Artigos da lista de resultados cujo título é o do jogo (podem ser vários: "God of War" de 2005 e de 2018),
/// os que falam de jogo primeiro.
pub fn pick_candidates(results: &[(String, String)], game_title: &str) -> Vec<String> {
    let names: Vec<String> = results.iter().map(|(t, _)| strip_disambiguation(t)).collect();
    let idx = crate::covers::build_index(names);
    let Some(hit) = crate::covers::best_match(&[game_title], &idx) else {
        return vec![];
    };
    let same: Vec<&(String, String)> = results
        .iter()
        .filter(|(t, _)| strip_disambiguation(t) == hit.name)
        .collect();
    let is_game = |(t, snip): &&(String, String)| {
        let s = snip.to_lowercase();
        let tl = t.to_lowercase();
        s.contains("game") || s.contains("jogo") || tl.contains("game") || tl.contains("jogo")
    };
    let mut out: Vec<String> = same.iter().filter(|r| is_game(r)).map(|r| r.0.clone()).collect();
    out.extend(same.iter().filter(|r| !is_game(r)).map(|r| r.0.clone()));
    out
}

/// O texto ou as plataformas do artigo citam o console do jogo? (evita pegar o jogo homônimo de outra época)
pub fn mentions_console(d: &Details, consoles: &[String]) -> bool {
    let hay = d.synopsis.to_lowercase();
    consoles.iter().filter(|c| c.chars().count() >= 3).any(|c| {
        let c = c.to_lowercase();
        hay.contains(&c)
            || d.platforms.iter().any(|p| {
                let p = p.to_lowercase();
                p.contains(&c) || c.contains(&p)
            })
    })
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

fn search_q(ag: &ureq::Agent, lang: &str, q: &str) -> Result<Vec<(String, String)>, bool> {
    let url = format!(
        "https://{lang}.wikipedia.org/w/api.php?action=query&list=search&srsearch={}&srlimit=6&format=json",
        crate::covers::pct(q)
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

/// Resultados da busca com o console no texto (acha "God of War (2005)") e sem ele, sem repetir.
fn search(ag: &ureq::Agent, lang: &str, title: &str, consoles: &[String]) -> Result<Vec<(String, String)>, bool> {
    let hint = search_hint(lang);
    let mut all: Vec<(String, String)> = vec![];
    let mut err = None;
    let mut queries = vec![];
    if let Some(c) = consoles.first() {
        queries.push(format!("{title} {c} {hint}"));
    }
    queries.push(format!("{title} {hint}"));
    for q in queries {
        match search_q(ag, lang, &q) {
            Ok(r) => {
                for x in r {
                    if !all.iter().any(|y| y.0 == x.0) {
                        all.push(x);
                    }
                }
            }
            Err(e) => err = Some(e),
        }
        // a busca com o console já achou artigos com o nome do jogo: não precisa da segunda
        if !pick_candidates(&all, title).is_empty() {
            break;
        }
    }
    if all.is_empty() {
        if let Some(e) = err {
            return Err(e);
        }
    }
    Ok(all)
}

/// O que o Wikidata sabe do jogo.
#[derive(Default, Debug, PartialEq)]
pub struct Facts {
    pub genres: Vec<String>,
    pub developers: Vec<String>,
    pub publishers: Vec<String>,
    pub platforms: Vec<String>,
    pub year: Option<i32>,
}

/// Lê as reivindicações do Wikidata: identificadores de gênero, desenvolvedora, publicadora, plataforma e o ano.
pub fn parse_claims(entity: &serde_json::Value) -> Facts {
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
    Facts {
        genres: ids("P136"),
        developers: ids("P178"),
        publishers: ids("P123"),
        platforms: ids("P400"),
        year,
    }
}

fn wikidata(ag: &ureq::Agent, qid: &str) -> Facts {
    let Ok(e) = get_json(
        ag,
        &format!("https://www.wikidata.org/w/api.php?action=wbgetentities&ids={qid}&props=claims&format=json"),
    ) else {
        return Facts::default();
    };
    let f = parse_claims(&e["entities"][qid]);
    let all: Vec<String> = f
        .genres
        .iter()
        .chain(&f.developers)
        .chain(&f.publishers)
        .chain(&f.platforms)
        .cloned()
        .collect();
    if all.is_empty() {
        return f;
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
    Facts {
        genres: map(f.genres),
        developers: map(f.developers),
        publishers: map(f.publishers),
        platforms: map(f.platforms),
        year: f.year,
    }
}

/// Resumo do artigo (texto e código do Wikidata); `None` se o artigo não tem texto.
fn summary(ag: &ureq::Agent, lang: &str, page: &str) -> Result<Option<(Details, String)>, bool> {
    let sum = get_json(
        ag,
        &format!(
            "https://{lang}.wikipedia.org/api/rest_v1/page/summary/{}",
            crate::covers::pct(&page.replace(' ', "_"))
        ),
    )?;
    let synopsis = sum["extract"].as_str().unwrap_or("").trim().to_string();
    if synopsis.is_empty() {
        return Ok(None);
    }
    let d = Details {
        title: sum["title"].as_str().unwrap_or(page).to_string(),
        synopsis,
        url: sum["content_urls"]["desktop"]["page"]
            .as_str()
            .unwrap_or("")
            .to_string(),
        lang: lang.to_string(),
        v: VERSION,
        ..Default::default()
    };
    Ok(Some((d, sum["wikibase_item"].as_str().unwrap_or("").to_string())))
}

fn add_facts(d: &mut Details, f: Facts) {
    d.genres = f.genres;
    d.developers = f.developers;
    d.publishers = f.publishers;
    d.platforms = f.platforms;
    d.year = f.year;
}

/// Busca os detalhes de um jogo do console dado. Com vários artigos de mesmo nome ("God of War" de 2005 e de
/// 2018), fica com o que cita o console; sem certeza, prefere não mostrar nada a mostrar outro jogo.
/// `Err(true)` = sem rede (ou serviço ocupado); `Err(false)` = não achei.
pub fn fetch(title: &str, consoles: &[String]) -> Result<Details, bool> {
    let ag = agent();
    let mut offline = false;
    for lang in ["pt", "en"] {
        let results = match search(&ag, lang, title, consoles) {
            Ok(r) => r,
            Err(o) => {
                offline |= o;
                continue;
            }
        };
        let candidates = pick_candidates(&results, title);
        let mut only: Option<(Details, String)> = None;
        for page in candidates.iter().take(3) {
            let (mut d, qid) = match summary(&ag, lang, page) {
                Ok(Some(x)) => x,
                Ok(None) => continue,
                Err(o) => {
                    offline |= o;
                    continue;
                }
            };
            // o texto já cita o console: confirmado sem consultar o Wikidata para decidir
            let by_text = mentions_console(&d, consoles);
            if !by_text && !qid.is_empty() {
                // confere as plataformas do Wikidata
                let f = wikidata(&ag, &qid);
                let mut probe = d.clone();
                probe.platforms = f.platforms.clone();
                if mentions_console(&probe, consoles) {
                    add_facts(&mut d, f);
                    return Ok(d);
                }
            } else if by_text {
                if !qid.is_empty() {
                    add_facts(&mut d, wikidata(&ag, &qid));
                }
                return Ok(d);
            }
            if candidates.len() == 1 {
                only = Some((d, qid)); // nome único: aceita mesmo sem citar o console
            }
        }
        if let Some((mut d, qid)) = only {
            if !qid.is_empty() {
                add_facts(&mut d, wikidata(&ag, &qid));
            }
            return Ok(d);
        }
    }
    Err(offline)
}

/// Pede os detalhes de um jogo em segundo plano (usa o arquivo guardado, se houver).
pub fn request(shared: &Shared, ctx: &egui::Context, id: &str, title: &str, consoles: Vec<String>) {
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
        let st = match fetch(&title, &consoles) {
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
        assert_eq!(
            pick_candidates(&r, "Resident Evil 4").first().map(|s| s.as_str()),
            Some("Resident Evil 4")
        );
        assert!(pick_candidates(&r, "Um Jogo Que Nao Existe Xyz").is_empty());
    }

    #[test]
    fn the_wikidata_claims_give_ids_and_the_earliest_year() {
        let e: serde_json::Value = serde_json::from_str(
            r#"{"claims":{
              "P136":[{"mainsnak":{"datavalue":{"value":{"id":"Q1"}}}},{"mainsnak":{"datavalue":{"value":{"id":"Q2"}}}}],
              "P178":[{"mainsnak":{"datavalue":{"value":{"id":"Q3"}}}}],
              "P123":[{"mainsnak":{"datavalue":{"value":{"id":"Q4"}}}}],
              "P400":[{"mainsnak":{"datavalue":{"value":{"id":"Q5"}}}}],
              "P577":[{"mainsnak":{"datavalue":{"value":{"time":"+2010-03-16T00:00:00Z"}}}},
                      {"mainsnak":{"datavalue":{"value":{"time":"+2009-12-01T00:00:00Z"}}}}]}}"#,
        )
        .unwrap();
        let f = parse_claims(&e);
        assert_eq!(f.genres, ["Q1", "Q2"]);
        assert_eq!(f.developers, ["Q3"]);
        assert_eq!(f.publishers, ["Q4"]);
        assert_eq!(f.platforms, ["Q5"]);
        assert_eq!(f.year, Some(2009));
    }

    #[test]
    fn homonym_games_are_all_candidates_and_the_console_picks_the_right_one() {
        let r = vec![
            (
                "God of War (jogo eletrônico de 2018)".to_string(),
                "é um jogo eletrônico de 2018".to_string(),
            ),
            (
                "God of War (jogo eletrônico)".to_string(),
                "é um jogo eletrônico de 2005".to_string(),
            ),
            ("God of War".to_string(), "a franquia".to_string()),
        ];
        let c = pick_candidates(&r, "God of War");
        assert_eq!(c.len(), 3, "os três têm o mesmo nome: {c:?}");
        let mk = |syn: &str, plats: &[&str]| Details {
            synopsis: syn.into(),
            platforms: plats.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        };
        let ps2 = vec!["PlayStation 2".to_string(), "PS2".to_string()];
        assert!(
            mentions_console(&mk("Foi lançado para PlayStation 2 em 2005", &[]), &ps2),
            "pelo texto"
        );
        assert!(
            mentions_console(&mk("Um jogo.", &["PlayStation 2", "PlayStation 3"]), &ps2),
            "pela plataforma"
        );
        assert!(
            !mentions_console(
                &mk(
                    "Lançado em 2018 para PlayStation 4 e Windows.",
                    &["PlayStation 4", "Windows"]
                ),
                &ps2
            ),
            "o jogo de 2018 não é o de PS2"
        );
        // "PS" curto demais não vale (casaria com qualquer palavra)
        assert!(!mentions_console(&mk("Um jogo de aventura", &[]), &["PS".to_string()]));
        // nomes do sistema e do Wikidata que só diferem por uma palavra ("Nintendo GameCube" x "GameCube")
        assert!(mentions_console(
            &mk("x", &["GameCube"]),
            &["Nintendo GameCube".to_string()]
        ));
    }

    #[test]
    fn old_saved_details_without_the_version_are_fetched_again() {
        let id = format!("teste-versao-{}", std::process::id());
        let mut d = Details {
            synopsis: "texto".into(),
            v: VERSION,
            ..Default::default()
        };
        save(&id, &d);
        assert!(load_cached(&id).is_some());
        d.v = 0;
        save(&id, &d);
        assert!(load_cached(&id).is_none(), "arquivo de versão antiga é descartado");
        let _ = std::fs::remove_file(file(&id));
    }

    #[test]
    fn search_snippets_lose_their_html() {
        assert_eq!(
            strip_tags("a <span class=\"x\">video game</span> &amp; more"),
            "a video game & more"
        );
    }

    /// Rede real: o mesmo nome em consoles diferentes dá jogos diferentes (God of War de 2005 e de 2018).
    #[test]
    #[ignore]
    fn real_homonym_games_are_told_apart_by_console() {
        let n = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let ps2 = fetch("God of War", &n(&["PlayStation 2", "PS2"])).expect("PS2");
        let ps4 = fetch("God of War", &n(&["PlayStation 4", "PS4"])).expect("PS4");
        println!(
            "PS2: {} ano={:?} plat={:?}\n   {}",
            ps2.title,
            ps2.year,
            ps2.platforms,
            &ps2.synopsis.chars().take(140).collect::<String>()
        );
        println!("PS4: {} ano={:?} plat={:?}", ps4.title, ps4.year, ps4.platforms);
        assert_eq!(ps2.year, Some(2005), "o de PS2 é de 2005");
        assert_eq!(ps4.year, Some(2018), "o de PS4 é de 2018");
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
            let d = fetch(t, &["PlayStation 3".to_string(), "PS3".to_string()])
                .unwrap_or_else(|o| panic!("{t}: offline={o}"));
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
