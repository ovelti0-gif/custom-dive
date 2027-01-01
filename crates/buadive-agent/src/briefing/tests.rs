//! Le point de bout en bout, avec une fausse IA et de fausses pages. Aucun réseau.
use super::*;
use buadive_core::{ByokConfig, ProviderKind};
use std::os::unix::fs::PermissionsExt;

/// Une IA qui balaie, raconte et relit. Une histoire citée par l'utilisateur est faible, un lien est inventé, un article est fermé.
const FAKE: &str = r#"import sys, json, re, time
p = sys.stdin.read()
kind = "codex" if "exec" in sys.argv else "claude"
def out(o): print(json.dumps(o), flush=True)
def proof(urls, text=""):
    body = " ".join(urls) + " " + text
    if kind == "claude": out({"type":"user","message":{"content":[{"type":"tool_result","content":body}]}})
    else: out({"type":"item.completed","item":{"type":"web_search","query":"q","results":body}})
def say(t):
    if kind == "claude": out({"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":t + "\n"}}})
    else: out({"type":"item.completed","item":{"type":"agent_message","text":t}})
T = [("Une loi encadre les modèles les plus puissants","Loi",5),("Un laboratoire publie un modèle ouvert","Modèles",4),("Une panne coupe un grand service pendant six heures","Panne",4),("Des chercheurs trouvent une faille dans des assistants","Sécurité",3),("Un fabricant ouvre une usine de puces","Puces",3),("Quatre cents robots lavent la vaisselle","Robots",1),("Un pays teste des bus autonomes","Transport",2),("Article fermé à tous","Fermé",2),("Un acteur connu critique les doublages","Culture",2),("Un hôpital mesure ses gains de temps","Santé",3)]
if "balayage large" in p:
    urls = [f"https://media{i}.fr/{i}" for i in range(len(T))] + [f"https://autre{i}.com/{i}" for i in range(len(T))]
    proof(urls)
    for i, (t, th, w) in enumerate(T):
        if th == "Robots" and "a aussi entendu parler" not in p: continue
        say(json.dumps({"titre":t,"pourquoi":f"Cela change {th}. Et la suite compte.","theme":th,"mot":th,"date":"2026-12-%02d" % (10+i),"poids":w,"citee":th=="Robots","sources":[{"url":f"https://media{i}.fr/{i}","nom":f"Média {i}","date":"2026-12-10"},{"url":f"https://autre{i}.com/{i}","nom":f"Autre {i}"}]}))
    say(json.dumps({"titre":"Histoire inventée","poids":5,"sources":[{"url":"https://jamais-vu.fr/x"}]}))
elif "UNE histoire" in p:
    u = re.findall(r'https://(?:media|autre)\d+\.(?:fr|com)/\d+', p)
    i = re.search(r'media(\d+)', p).group(1)
    proof(u, "On compte 12 500 essais selon la page.")
    say(json.dumps({"quoi":"Voici ce qui s'est passé. On compte 12 500 essais. On parle aussi de 98 765 cas.","avant":"Rien de tel avant.","maintenant":"Cela continue.","ailleurs":"Deux autres pays font pareil.","importance":"Cela touche tout le monde.","inconnu":"On ne sait pas combien cela coûte.","suite":"Une décision serait attendue.","dates":[{"date":"2026-12-10","titre":"Annonce","texte":""}],"chiffres":[{"nombre":"12 500","texte":"essais"}],"citations":[{"nom":"Quelqu'un","texte":"phrase que personne n'a jamais lue nulle part"}],"mots":[{"terme":"Essai","definition":"Un test."}],"sources":[{"url":x,"nom":"Média"} for x in u]}))
elif "avant publication" in p:
    proof(["https://officiel.org/communique"], "Le tribunal confirme la date.")
    say(json.dumps({"corrections":[{"avant":"Cela continue.","apres":"Le tribunal a confirmé que cela continue."}],"seules":[],"citations_a_retirer":[],"sources":[{"url":"https://officiel.org/communique","nom":"Tribunal","officielle":True}]}))
elif "Relis-les" in p:
    ids = [int(x) for x in re.findall(r'"id":(\d+)', p.split("Relis-les")[0])]
    say(json.dumps({"titre":"Le mois où tout s'accélère","sousTitre":"Les grandes histoires","essentiel":[{"id":x,"mot":"Clé","titre":"Fait %s" % "abc"[k % 3],"texte":"Une phrase."} for k, x in enumerate(ids[:4])],"contradictions":[{"ids":ids[:2],"texte":"Deux médias ne donnent pas la même date."}],"doublons":[]}))
if kind == "claude": out({"type":"result","is_error":False,"usage":{"output_tokens":1}})
else: out({"type":"turn.completed","usage":{"input_tokens":1,"output_tokens":1}})
"#;

struct Box_ { dir: std::path::PathBuf }
impl Drop for Box_ { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); } }
/// Un seul essai à la fois : le point affiché est unique.
static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn tools(kind: ProviderKind) -> (Box_, Tools) {
    let dir = std::env::temp_dir().join(format!("point-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("ia.py"), FAKE).unwrap();
    let exe = dir.join("ia");
    std::fs::write(&exe, format!("#!/bin/sh\nexec python3 {}/ia.py \"$@\"\n", dir.display())).unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    let desk = Desk { kind, byok: ByokConfig::default(), account: None, isolated: true, fast: "f".into(), strong: "s".into(), exe: Some(exe) };
    let read: Arc<dyn Fn(String) -> Later<Page> + Send + Sync> = Arc::new(|u| Box::pin(async move {
        // L'article 7 est fermé à tout le monde.
        ensure!(!u.ends_with("/7"), "réservé");
        Ok(Page { title: format!("Titre lu sur {u}"), text: "On compte 12 500 essais selon la page. Le reste est raconté ici.".into(), date: "2026-12-11".into(), url: u })
    }));
    let find: Arc<dyn Fn(String) -> Later<Vec<(String, String)>> + Send + Sync> = Arc::new(|_| Box::pin(async { Ok((0..5).map(|i| (format!("Lien {i}"), format!("https://media{i}.fr/{i}"))).collect()) }));
    (Box_ { dir }, Tools { desk, read, find })
}
async fn run(kind: ProviderKind, cited: &str, level: Level) -> (Result<(usize, String)>, Point, Box_) {
    let (b, t) = tools(kind);
    let live = Live::open(Point { sujet: "actualité IA".into(), jour: "2026-12-31".into(), niveau: level, ..Default::default() }).await.unwrap();
    let ticket = job(&live, "actualité IA");
    let r = gather(&live, &t, cited, false, &ticket).await;
    live.edit(|p| p.fini = true);
    ticket.finish(State::Stopped, "essai");
    let p = live.point.lock().clone();
    (r, p, b)
}

/// Le retour de l'utilisateur : une demande large, sans aucun exemple, donne plusieurs histoires différentes, racontées et sourcées.
#[tokio::test]
async fn a_broad_request_without_any_example_gives_several_sourced_stories() {
    let _one = ONE.lock().await;
    for kind in [ProviderKind::Claude, ProviderKind::Codex] {
        let (r, p, _b) = run(kind.clone(), "", Level::Complet).await;
        assert!(r.unwrap().0 >= 5, "{kind:?}");
        let told = build::told(&p);
        assert!(told.len() >= 5 && told.iter().map(|s| s.theme.as_str()).collect::<std::collections::BTreeSet<_>>().len() == told.len());
        assert!(told[0].titre.contains("loi"), "la plus importante d'abord : {}", told[0].titre);
        for s in &told {
            let d = s.dossier.as_ref().unwrap();
            assert!([&d.quoi, &d.avant, &d.maintenant, &d.ailleurs, &d.importance, &d.inconnu, &d.suite].iter().all(|t| !t.is_empty()));
            assert!(d.quoi.contains("12 500") && !d.quoi.contains("98 765"), "un chiffre lu nulle part disparaît");
            assert!(d.citations.is_empty(), "une citation introuvable disparaît");
            assert!(d.maintenant.contains("tribunal") && s.sources.iter().any(|x| x.officielle), "contrôlée auprès de la source officielle");
            assert!(s.sources.len() >= 2 && s.sources.iter().all(|x| x.ouverte && x.titre.starts_with("Titre lu")));
        }
        assert!(!p.stories.iter().any(|s| s.titre.contains("inventée")) && !told.iter().any(|s| s.titre.contains("fermé")));
        assert_eq!((p.titre.as_str(), p.essentiel.len(), p.contradictions.len()), ("Le mois où tout s'accélère", 4, 1));
        let data = build::data(&p);
        let first = &data["sections"][0]["blocs"][0];
        assert!(first["type"] == "dossier" && first["parties"].as_array().unwrap().len() == 7 && first["lire"][0]["titre"].as_str().unwrap().starts_with("Titre lu"));
        assert!(data["essentiel"][0]["vers"] == data["sections"][0]["theme"]);
    }
}

#[tokio::test]
async fn a_story_he_mentioned_is_checked_but_does_not_lead() {
    let _one = ONE.lock().await;
    let (r, p, _b) = run(ProviderKind::Claude, "des robots qui font la vaisselle", Level::Complet).await;
    r.unwrap();
    let at = p.stories.iter().position(|s| s.citee).expect("vérifiée quand même");
    assert!(at >= 5, "placée selon son importance : {at}");
    let (r, p, _b) = run(ProviderKind::Claude, "", Level::Rapide).await;
    r.unwrap();
    assert!(p.principales == 4 && build::data(&p)["sections"][0]["blocs"][0]["parties"].as_array().unwrap().len() == 3);
    assert_eq!((Level::asked("Fais-moi l'actu"), Level::asked("Fais-moi l'actu en deux mots")), (Level::Complet, Level::Rapide));
}

#[tokio::test]
async fn an_ai_without_search_reads_the_results_of_the_browser_or_says_what_is_missing() {
    let _one = ONE.lock().await;
    let (_b, mut t) = tools(ProviderKind::Kiro);
    t.find = Arc::new(|_| Box::pin(async { bail!("les résultats de recherche ne sont pas lisibles dans ton navigateur") }));
    let e = work::sweep(&t, "IA", 0, "", &[], &|_| {}).await.unwrap_err().to_string();
    assert!(e.contains("navigateur") && !e.contains("Claude"), "{e}");
}

/// Un modèle local, sans recherche à lui : le navigateur trouve, notre lecteur lit, le modèle résume.
#[tokio::test]
async fn a_local_model_works_from_the_pages_the_browser_found() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let _one = ONE.lock().await;
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (_b, mut t) = tools(ProviderKind::OpenAiByok);
    t.desk.byok.openai_base_url = format!("http://{}", l.local_addr().unwrap());
    let seen = Arc::new(parking_lot::Mutex::new(String::new()));
    let log = seen.clone();
    buadive_core::halt::spawn(async move {
        while let Ok((mut s, _)) = l.accept().await {
            let mut all = Vec::new();
            let mut buf = [0u8; 65_536];
            loop {
                let n = s.read(&mut buf).await.unwrap_or(0);
                all.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&all).to_string();
                let want = text.to_lowercase().split("content-length: ").nth(1).and_then(|r| r.lines().next().and_then(|l| l.trim().parse::<usize>().ok()));
                if n == 0 || text.split_once("\r\n\r\n").is_some_and(|(_, b)| Some(b.len()) >= want && want.is_some()) { *log.lock() = text; break; }
            }
            let said = serde_json::json!({"titre": "Une loi encadre les modèles", "pourquoi": "Cela compte.", "poids": 5, "sources": [{"url": "https://media0.fr/0", "nom": "Média"}, {"url": "https://invente.fr/"}]}).to_string();
            let body = serde_json::json!({"choices": [{"message": {"content": said}}]}).to_string();
            let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await;
        }
    });
    let s = work::sweep(&t, "IA", 0, "", &[], &|_| {}).await.unwrap();
    assert_eq!((s.len(), s[0].sources.len(), s[0].sources[0].url.as_str()), (1, 1, "https://media0.fr/0"));
    assert!(seen.lock().contains("On compte 12 500 essais"), "le modèle a reçu les pages lues");
}

#[test]
fn the_page_escapes_everything_and_never_calls_the_network() {
    let evil = "</script><script>alert(1)</script>";
    let p = Point { sujet: evil.into(), titre: evil.into(), fini: true, principales: 1, stories: vec![Story { id: 1, titre: evil.into(), dossier: Some(story::Dossier { quoi: evil.into(), ..Default::default() }), sources: vec![story::Source { url: "https://a.fr/".into(), nom: evil.into(), ouverte: true, ..Default::default() }], ..Default::default() }], ..Default::default() };
    for html in [build::saved(&p), build::live(&p, 3, "abc")] {
        assert!(!html.contains("alert(1)</script>") && !html.contains("googleapis") && !html.contains("/*DONNEES*/"));
    }
    assert!(build::saved(&p).contains("default-src 'none'"));
    assert!(build::live(&p, 3, "abc").matches("<script nonce=\"abc\">").count() >= 2);
}

#[tokio::test]
async fn the_window_page_is_only_served_to_itself() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let _one = ONE.lock().await;
    let live = Live::open(Point { sujet: "x".into(), ..Default::default() }).await.unwrap();
    let addr = live.url().split('/').nth(2).unwrap().to_string();
    let get = async |path: &str, host: &str| { let mut s = tokio::net::TcpStream::connect(&addr).await.unwrap(); s.write_all(format!("GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n").as_bytes()).await.unwrap(); let mut b = String::new(); let _ = s.read_to_string(&mut b).await; b };
    let path = format!("/{}", live.url().split('/').skip(3).collect::<Vec<_>>().join("/"));
    assert!(get(&path, &addr).await.starts_with("HTTP/1.1 200"));
    assert!(get("/", &addr).await.starts_with("HTTP/1.1 404") && get(&path, "pirate.fr").await.starts_with("HTTP/1.1 404"));
    assert!(get(&format!("{path}etat"), &addr).await.contains("\"fini\":false"));
    live.close();
    assert!(view::current().is_none());
}

/// Avant la fin des contrôles : le premier écran seulement. Une mise à jour garde ce qui était déjà vérifié.
#[test]
fn only_the_first_screen_shows_before_the_checks_are_done() {
    let s = |id: usize, checked: bool| Story { id, titre: format!("Histoire {id}"), theme: format!("T{id}"), verifiee: checked, dossier: Some(story::Dossier { quoi: "Fait.".into(), ..Default::default() }), ..Default::default() };
    let mut p = Point { principales: 2, stories: vec![s(1, false), s(2, false)], essentiel: vec![Essential { id: 1, titre: "Une loi".into(), ..Default::default() }], ..Default::default() };
    let d = build::data(&p);
    assert!(d["sections"].as_array().unwrap().is_empty() && d["essentiel"][0]["titre"] == "Une loi");
    p.stories[1].verifiee = true;
    assert_eq!(build::told(&p).len(), 1);
    p.fini = true;
    assert_eq!(build::told(&p).len(), 2);
}

/// Pour regarder la page : `POINT_APERCU=dossier cargo test ... apercu -- --ignored`.
#[tokio::test]
#[ignore]
async fn apercu() {
    let _one = ONE.lock().await;
    let out = std::path::PathBuf::from(std::env::var("POINT_APERCU").unwrap());
    let (r, mut p, _b) = run(ProviderKind::Claude, "", Level::Complet).await;
    r.unwrap();
    std::fs::write(out.join("fini.html"), build::saved(&p)).unwrap();
    // Au milieu de la recherche : deux histoires prêtes.
    p.fini = false;
    let live = Live::open(p).await.unwrap();
    live.say("Je lis les articles et je recoupe, histoire 2/8, encore environ 50 s", 0.36);
    std::fs::write(out.join("adresse.txt"), live.url()).unwrap();
    tokio::time::sleep(std::time::Duration::from_secs(25)).await;
}
