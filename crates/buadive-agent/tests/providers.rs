//! Le même travail avec quatre fournisseurs : Claude Code, Codex, une clé API, un modèle local. Tout est simulé :
//! de faux programmes parlent leur vrai format, et un faux serveur répond sur 127.0.0.1. Aucun réseau, aucun compte.
#![cfg(unix)]
use buadive_agent::{AgentHarness, ToolExecutor};
use buadive_core::{AppConfig, ProviderKind, SteerEvent, SteeringHub, TraceEventKind, TraceStore};
use buadive_cursor::AppCatalog;
use buadive_providers::ProviderEngine;
use buadive_uia::UiaEngine;
use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

/// Ce que répond le faux modèle, le même partout.
const BRAIN: &str = r#"
import json
def brain(text):
    t = text.lower()
    if "[[panne]]" in t: return None
    if "[[suite]]" in t or "result" in t and "[[fait]]" in t: return json.dumps({"done":"C'est fait."})
    if "[[dessin]]" in t: return json.dumps({"steps":[{"tool":"draw_svg","args":{"svg":"<svg viewBox='0 0 10 10'><circle cx='5' cy='5' r='4'/></svg>"}}]})
    if "[[point]]" in t: return json.dumps({"steps":[{"tool":"briefing","args":{"action":"read"}}]})
    if "[[parallele]]" in t: return json.dumps({"steps":[{"tool":"parallel","args":{"tasks":[{"goal":"a","url":"https://exemple.fr/a"},{"goal":"b","url":"https://exemple.fr/b"}]}}]})
    return json.dumps({"done":"Bonjour, je suis là."})
"#;
const CLAUDE: &str = r#"
import sys
for line in sys.stdin:
    c = json.loads(line)["message"]["content"]
    text = c if isinstance(c, str) else c[-1]["text"]
    a = brain(text)
    if a is None: print(json.dumps({"type":"result","is_error":True,"result":"API Error: 529 overloaded_error"}), flush=True); continue
    print(json.dumps({"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":a}}}), flush=True)
    print(json.dumps({"type":"result","is_error":False,"result":a}), flush=True)
"#;
const CODEX: &str = r#"
import sys, time
def out(o): print(json.dumps(o), flush=True)
n = 0
for line in sys.stdin:
    m = json.loads(line)
    if "id" not in m or "method" not in m: continue
    k, p = m["method"], m.get("params") or {}
    if k == "thread/start": n += 1; out({"id":m["id"],"result":{"thread":{"id":"t%d" % n}}})
    elif k == "config/read": out({"id":m["id"],"result":{"config":{"mcp_servers":{}}}})
    elif k == "skills/list": out({"id":m["id"],"result":{"data":[{"cwd":"x","skills":[],"errors":[]}]}})
    elif k == "turn/start":
        n += 1; t, u = p["threadId"], "u%d" % n
        out({"id":m["id"],"result":{"turn":{"id":u}}}); out({"method":"turn/started","params":{"threadId":t,"turn":{"id":u}}}); time.sleep(0.05)
        a = brain(" ".join(i.get("text","") for i in p["input"]))
        if a is None: out({"method":"turn/completed","params":{"threadId":t,"turn":{"id":u,"status":"failed","error":{"message":"server overloaded"}}}}); continue
        out({"method":"item/agentMessage/delta","params":{"threadId":t,"turnId":u,"delta":a}})
        out({"method":"turn/completed","params":{"threadId":t,"turn":{"id":u,"status":"completed"}}})
    else: out({"id":m["id"],"result":{}})
"#;

/// Un serveur au format OpenAI, comme une clé API ou un modèle local. La réponse vient du même faux modèle.
async fn server(brain: std::path::PathBuf) -> String {
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move {
        loop {
            let Ok((s, _)) = l.accept().await else { return };
            let brain = brain.clone();
            tokio::spawn(async move {
                let mut s = BufReader::new(s);
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    if s.read_line(&mut line).await.unwrap_or(0) == 0 { return; }
                    if line.trim().is_empty() { break; }
                    if let Some(v) = line.to_lowercase().strip_prefix("content-length: ") { length = v.trim().parse().unwrap(); }
                }
                let mut body = vec![0; length];
                if s.read_exact(&mut body).await.is_err() { return; }
                let v: Value = serde_json::from_slice(&body).unwrap_or_default();
                let last = v["messages"].as_array().and_then(|m| m.last()).map(|m| m["content"].to_string()).unwrap_or_default();
                let said = std::process::Command::new("python3").arg(&brain).arg(&last).output().unwrap();
                let said = String::from_utf8_lossy(&said.stdout).trim().to_string();
                let (status, json) = if said.is_empty() { ("503 Service Unavailable", json!({"error": {"message": "overloaded"}}).to_string()) } else { ("200 OK", json!({"choices": [{"message": {"content": said}}]}).to_string()) };
                let _ = s.get_mut().write_all(format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{json}", json.len()).as_bytes()).await;
            });
        }
    });
    url
}

#[test]
fn the_same_work_with_every_kind_of_provider() {
    let dir = std::env::temp_dir().join(format!("fournisseurs-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(dir.join("config")).unwrap();
    for (name, code) in [("claude", CLAUDE), ("codex", CODEX)] {
        let p = dir.join(name);
        std::fs::write(&p, format!("#!/usr/bin/env python3\n{BRAIN}\n{code}")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let brain = dir.join("cerveau.py");
    std::fs::write(&brain, format!("{BRAIN}\nimport sys\na = brain(sys.argv[1])\nif a: print(a)\n")).unwrap();
    // SAFETY: seul essai de ce fichier, avant tout autre fil. Le vrai compte n'est jamais touché.
    unsafe {
        std::env::set_var("PATH", format!("{}:{}", dir.display(), std::env::var("PATH").unwrap_or_default()));
        std::env::set_var("XDG_CONFIG_HOME", dir.join("config"));
    }
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
    rt.block_on(matrix(&brain));
    let _ = std::fs::remove_dir_all(dir);
}

async fn matrix(brain: &std::path::Path) {
    let url = server(brain.to_path_buf()).await;
    let uia = UiaEngine::start().unwrap();
    let mut table = String::new();
    let mut wrong = Vec::new();
    for who in std::env::var("QUI").map_or(vec!["Claude Code", "Codex", "clé API", "modèle local"], |q| vec![match q.as_str() { "codex" => "Codex", "local" => "modèle local", "cle" => "clé API", _ => "Claude Code" }]) {
        for (task, goal, tool) in [("commande", "dis bonjour", None), ("dessin", "[[dessin]] un rond", Some("draw_svg")), ("point", "[[point]] ouvert", Some("briefing")), ("parallèle", "[[parallele]] deux pages", Some("parallel")), ("panne", "[[panne]] du service", None)] {
            let hub = SteeringHub::new();
            let mut rx = hub.subscribe();
            let harness = AgentHarness::new(ProviderEngine::new(), ToolExecutor::new(uia.clone(), None, AppCatalog::new_indexed()), TraceStore::new(), hub.clone());
            let mut cfg = AppConfig { animate_cursor: false, ..Default::default() };
            cfg.provider = match who { "Claude Code" => ProviderKind::Claude, "Codex" => ProviderKind::Codex, _ => ProviderKind::OpenAiByok };
            if cfg.provider == ProviderKind::OpenAiByok { cfg.byok.openai_base_url = url.clone(); cfg.model = "essai".into(); }
            if cfg.provider == ProviderKind::Codex { cfg.model = "gpt-6-luna".into(); }
            if who == "clé API" { cfg.byok.openai_api_key = "essai".into(); }
            let run = harness.run_with_events(SteerEvent::text_final(goal, 3), cfg, Some(-1), None, &mut rx);
            let Ok(r) = tokio::time::timeout(Duration::from_secs(40), run).await else { if std::env::var_os("QUI").is_some() { println!("{}", harness.traces.latest_run().unwrap().events.iter().map(|e| format!("{:?} {} {}\n", e.kind, e.title, e.content.chars().take(300).collect::<String>())).collect::<String>()); } wrong.push(format!("{who}/{task}: pas de fin")); continue };
            let (ok, said) = match r { Ok(r) => (r.success, buadive_agent::words::plain(&r.summary)), Err(e) => (false, format!("ERREUR {e:#}")) };
            let trace = harness.traces.latest_run().unwrap();
            let called = |t: &str| trace.events.iter().any(|e| matches!(e.kind, TraceEventKind::ToolCall | TraceEventKind::StreamAction) && e.tool_name.as_deref() == Some(t));
            table += &format!("{who:<13} {task:<10} {} {}\n", if ok { "réussi" } else { "échec " }, said.chars().take(130).collect::<String>());
            match (task, tool) {
                ("commande", _) if !ok || !said.contains("Bonjour") => wrong.push(format!("{who}/{task}: {said}")),
                // Pas d'écran ici : l'outil est bien demandé, son effet ne peut pas se voir.
                (_, Some(t)) if !called(t) => wrong.push(format!("{who}/{task}: {t} jamais lancé, {said}")),
                ("panne", _) if ok => wrong.push(format!("{who}/{task}: une panne annoncée comme réussie")),
                _ => {}
            }
            if ["Settings", "unavailable", "Retry"].iter().any(|w| said.contains(w)) { wrong.push(format!("{who}/{task}: anglais, {said}")); }
            if said.trim().is_empty() || said.starts_with("ERREUR") { wrong.push(format!("{who}/{task}: aucune phrase claire ({said})")); }
            if who != "Claude Code" && said.contains("Claude") { wrong.push(format!("{who}/{task}: parle de Claude, {said}")); }
        }
    }
    println!("{table}");
    assert!(wrong.is_empty(), "\n{table}\n{}", wrong.join("\n"));
}
