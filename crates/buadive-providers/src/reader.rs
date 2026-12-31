//! Ouvre une page publique et en rend le texte, sans modèle ni navigateur. Le même lecteur sert à toutes les IA.
//! Une page piégée ne peut pas faire visiter les appareils de la maison : chaque adresse, redirection comprise, est vérifiée.
use buadive_core::sayf;
use buadive_core::persona::say;
use anyhow::{Result, anyhow, ensure};
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

#[derive(Debug, Clone, Default)]
pub struct Page { pub url: String, pub title: String, pub text: String, /// AAAA-MM-JJ, si la page le dit.
    pub date: String }

const MOST: usize = 1_500_000;

/// Adresse d'Internet, pas du réseau local ni de la machine.
pub fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => { let o = v.octets(); !(v.is_private() || v.is_loopback() || v.is_link_local() || v.is_broadcast() || v.is_documentation() || v.is_unspecified() || v.is_multicast()
            || o[0] == 0 || o[0] >= 240 || (o[0] == 100 && (64..128).contains(&o[1])) || (o[0] == 198 && (18..20).contains(&o[1])) || (o[0] == 192 && o[1] == 0 && o[2] == 0)) }
        IpAddr::V6(v) => match v.to_ipv4_mapped() { Some(v4) => public(IpAddr::V4(v4)), None => { let s = v.segments(); !(v.is_loopback() || v.is_unspecified() || v.is_multicast() || (s[0] & 0xfe00) == 0xfc00 || (s[0] & 0xffc0) == 0xfe80 || s[0] == 0x64 || s[0] == 0x2002 || (s[0] == 0x2001 && s[1] < 0x200)) } },
    }
}

pub async fn read(url: &str) -> Result<Page> { fetch(url, false).await }

async fn fetch(url: &str, here: bool) -> Result<Page> {
    let mut at = reqwest::Url::parse(url).map_err(|_| anyhow!("adresse illisible"))?;
    for _ in 0..5 {
        ensure!(matches!(at.scheme(), "http" | "https") && at.username().is_empty() && at.password().is_none(), "{}", say("adresse refusée", "address refused"));
        let host = at.host_str().ok_or_else(|| anyhow!("adresse sans site"))?.to_string();
        let port = at.port_or_known_default().unwrap_or(443);
        ensure!(here || matches!(port, 80 | 443), "{}", say("port refusé", "port refused"));
        let ips: Vec<SocketAddr> = tokio::net::lookup_host((host.trim_matches(['[', ']']), port)).await?.collect();
        ensure!(!ips.is_empty() && (here || ips.iter().all(|a| public(a.ip()))), "{}", say("adresse du réseau local refusée", "local network address refused"));
        // Connexion à l'adresse vérifiée, pas à une autre que le nom donnerait une seconde plus tard.
        let http = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).timeout(Duration::from_secs(9)).resolve_to_addrs(&host, &ips).no_proxy()
            .user_agent("Mozilla/5.0 (compatible; desktop-assistant reader)").build()?;
        let mut r = http.get(at.clone()).header("Accept", "text/html,application/xhtml+xml,text/plain").header("Accept-Language", "fr,en;q=0.8").send().await?;
        if r.status().is_redirection() {
            let to = r.headers().get("location").and_then(|v| v.to_str().ok()).ok_or_else(|| anyhow!("redirection sans adresse"))?;
            at = at.join(to)?;
            continue;
        }
        ensure!(r.status().is_success(), "{}", sayf!("la page répond {}", "the page answers {}", r.status().as_u16()));
        let kind = r.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").to_lowercase();
        ensure!(kind.is_empty() || kind.contains("html") || kind.contains("text/plain"), "{}", say("ce n'est pas une page de texte", "this is not a text page"));
        let mut body = Vec::new();
        while let Some(part) = r.chunk().await? { body.extend_from_slice(&part); if body.len() > MOST { break; } }
        let html = String::from_utf8_lossy(&body);
        let text = visible(&html);
        ensure!(text.split_whitespace().count() >= 20, "{}", say("page vide ou réservée", "empty or private page"));
        return Ok(Page { url: at.to_string(), title: title(&html), date: date(&html), text });
    }
    Err(anyhow!("trop de redirections"))
}

fn entity(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest.char_indices().take(12).find(|(_, c)| *c == ';').map(|(i, _)| i);
        let known = end.and_then(|e| {
            let name = &rest[1..e];
            let c = match name {
                "amp" => '&', "lt" => '<', "gt" => '>', "quot" => '"', "apos" | "rsquo" | "lsquo" => '\'', "nbsp" => ' ', "laquo" => '«', "raquo" => '»', "ldquo" => '“', "rdquo" => '”', "hellip" => '…', "ndash" => '–', "mdash" => '—', "euro" => '€',
                "eacute" => 'é', "egrave" => 'è', "agrave" => 'à', "ecirc" => 'ê', "ccedil" => 'ç', "ocirc" => 'ô', "ucirc" => 'û', "icirc" => 'î', "acirc" => 'â', "ugrave" => 'ù',
                n => { let n = n.strip_prefix('#')?; let v = match n.strip_prefix(['x', 'X']) { Some(h) => u32::from_str_radix(h, 16).ok()?, None => n.parse().ok()? }; char::from_u32(v)? }
            };
            Some((c, e + 1))
        });
        match known { Some((c, n)) => { out.push(c); rest = &rest[n..]; } None => { out.push('&'); rest = &rest[1..]; } }
    }
    out + rest
}

/// Le texte que lit un humain : ni scripts, ni styles, ni menus.
fn visible(html: &str) -> String {
    let low = html.to_ascii_lowercase();
    // L'article s'il est balisé, sinon toute la page.
    let (mut i, stop) = match (low.find("<article"), low.rfind("</article>")) { (Some(a), Some(b)) if b > a + 800 => (a, b), _ => (low.find("<body").unwrap_or(0), html.len()) };
    let mut out = String::new();
    while i < stop {
        let Some(open) = low[i..stop].find('<').map(|p| p + i) else { out.push_str(&html[i..stop]); break };
        out.push_str(&html[i..open]);
        let tag: String = low[open + 1..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '!').collect();
        if low[open..].starts_with("<!--") { i = low[open..stop].find("-->").map_or(stop, |p| open + p + 3); continue; }
        if matches!(tag.as_str(), "script" | "style" | "noscript" | "svg" | "nav" | "footer" | "aside" | "form" | "template" | "iframe") {
            let end = format!("</{tag}");
            i = low[open..stop].find(&end).and_then(|p| low[open + p..stop].find('>').map(|q| open + p + q + 1)).unwrap_or(stop);
            continue;
        }
        let close = low[open..stop].find('>').map_or(stop, |p| open + p + 1);
        if matches!(tag.as_str(), "p" | "br" | "div" | "li" | "h1" | "h2" | "h3" | "tr" | "section") || low[open..].starts_with("</p") || low[open..].starts_with("</li") || low[open..].starts_with("</h") { out.push('\n'); } else { out.push(' '); }
        i = close;
    }
    entity(&out).lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| l.chars().count() > 2).collect::<Vec<_>>().join("\n")
}
fn title(html: &str) -> String {
    let low = html.to_ascii_lowercase();
    let Some(a) = low.find("<title").and_then(|a| low[a..].find('>').map(|g| a + g + 1)) else { return String::new() };
    let b = low[a..].find("</title").map_or(a, |p| a + p);
    entity(&html[a..b]).split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect()
}
fn date(html: &str) -> String {
    for mark in ["article:published_time", "\"datepublished\"", "datepublished", "og:published_time", "<time"] {
        let low = html.to_ascii_lowercase();
        let Some(i) = low.find(mark) else { continue };
        let near: String = html[i..].chars().take(220).collect();
        let b = near.as_bytes();
        for k in 0..b.len().saturating_sub(9) {
            let w = &b[k..k + 10];
            if w[..4].iter().all(u8::is_ascii_digit) && w[4] == b'-' && w[5..7].iter().all(u8::is_ascii_digit) && w[7] == b'-' && w[8..].iter().all(u8::is_ascii_digit) && w[0] == b'2' { return String::from_utf8_lossy(w).into_owned(); }
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn local_addresses_are_never_public() {
        for bad in ["127.0.0.1", "10.0.0.5", "192.168.1.1", "172.16.3.4", "169.254.169.254", "100.64.0.1", "0.0.0.0", "::1", "fe80::1", "fd00::1", "::ffff:192.168.1.1", "64:ff9b::7f00:1", "2002:7f00:1::"] { assert!(!public(bad.parse().unwrap()), "{bad}"); }
        for good in ["93.184.216.34", "2606:2800:220:1::1"] { assert!(public(good.parse().unwrap()), "{good}"); }
    }

    #[test]
    fn only_the_readable_text_is_kept() {
        let html = "<html><head><title>L&rsquo;info &amp; plus</title><meta property=\"article:published_time\" content=\"2026-12-22T08:00:00Z\"></head><body><nav>Menu Menu</nav><script>var x='<p>non</p>'</script><p>Le robot lave&nbsp;400 assiettes.</p><!-- caché --><footer>Pied</footer></body></html>";
        assert_eq!((title(html).as_str(), date(html).as_str(), visible(html).as_str()), ("L'info & plus", "2026-12-22", "Le robot lave 400 assiettes."));
        assert!(visible("<p>Été &amp; hiver, 3 &lt; 4</p>").contains("Été & hiver, 3 < 4"));
    }

    #[tokio::test]
    async fn a_page_is_read_and_a_redirect_to_the_house_is_refused() {
        assert!(read("http://127.0.0.1/").await.is_err() && read("http://localhost/").await.is_err() && read("file:///etc/passwd").await.is_err() && read("https://a:b@example.com/").await.is_err());
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        tokio::spawn(async move { while let Ok((mut s, _)) = l.accept().await {
            let mut b = [0; 2048]; let n = s.read(&mut b).await.unwrap_or(0);
            let body = format!("<title>Ok</title><p>{}</p>", "mot ".repeat(40));
            let r = if b[..n].starts_with(b"GET /va") { "HTTP/1.1 302 Found\r\nLocation: file:///etc/passwd\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into() } else { format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()) };
            let _ = s.write_all(r.as_bytes()).await;
        } });
        assert_eq!(fetch(&format!("http://127.0.0.1:{port}/a"), true).await.unwrap().title, "Ok");
        assert!(fetch(&format!("http://127.0.0.1:{port}/va"), true).await.is_err());
    }
}
