//! Dessin d'un coup : le modèle décrit une image en SVG, le PC la calcule et la colle.
use anyhow::{Result, anyhow, bail, ensure};
use resvg::{tiny_skia, usvg};
use std::sync::{Arc, OnceLock};

/// Répare les oublis courants avant de lire le SVG.
fn tidy(svg: &str) -> Result<String> {
    let start = svg.find("<svg").ok_or_else(|| anyhow!("svg must start with <svg"))?;
    let mut s = svg[start..].to_string();
    match s.rfind("</svg>") { Some(end) => s.truncate(end + 6), None => bail!("svg is cut before </svg>: make it shorter") }
    let head = s.find('>').unwrap_or(0);
    if !s[..head].contains("xmlns=") { s.insert_str(4, " xmlns='http://www.w3.org/2000/svg'"); }
    if s.contains("xlink:") && !s[..head].contains("xmlns:xlink") { s.insert_str(4, " xmlns:xlink='http://www.w3.org/1999/xlink'"); }
    // « & » isolé dans un texte.
    let mut out = String::with_capacity(s.len());
    for (i, part) in s.split('&').enumerate() {
        if i > 0 {
            let known = part.split_once(';').is_some_and(|(n, _)| n.starts_with('#') || matches!(n, "amp" | "lt" | "gt" | "quot" | "apos"));
            out.push_str(if known { "&" } else { "&amp;" });
        }
        out.push_str(part);
    }
    Ok(out)
}

fn fonts() -> Arc<usvg::fontdb::Database> {
    static FONTS: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    FONTS.get_or_init(|| { let mut db = usvg::fontdb::Database::new(); db.load_system_fonts(); Arc::new(db) }).clone()
}

/// Image recadrée et réduite (moyenne des pixels) à la taille d'une toile.
pub fn fit((pw, ph, px): (usize, usize, &[u8]), w: usize, h: usize) -> Result<Vec<[u8; 3]>> {
    ensure!(pw > 0 && ph > 0 && px.len() >= pw * ph * 4, "empty picture");
    let scale = (pw as f32 / w as f32).min(ph as f32 / h as f32);
    let (ox, oy) = ((pw as f32 - w as f32 * scale) / 2., (ph as f32 - h as f32 * scale) / 2.);
    let half = (scale / 2.).max(0.8);
    Ok((0..w * h).map(|i| {
        let (cx, cy) = (ox + ((i % w) as f32 + 0.5) * scale, oy + ((i / w) as f32 + 0.5) * scale);
        let range = |c: f32, max: usize| ((c - half).max(0.) as usize).min(max - 1)..((c + half).ceil() as usize).clamp(1, max);
        let (mut s, mut n) = ([0u32; 3], 0u32);
        for y in range(cy, ph) { for x in range(cx, pw) { let p = &px[(y * pw + x) * 4..]; for k in 0..3 { s[k] += p[k] as u32; } n += 1; } }
        s.map(|v| (v / n.max(1)) as u8)
    }).collect())
}

/// L'image exactement à la taille d'une toile, recadrée pour la remplir sans la déformer.
pub fn pixels(svg: &str, w: usize, h: usize) -> Result<Vec<[u8; 3]>> {
    let probe = render(svg, 400)?;
    let ratio = probe.0 as f32 / probe.1 as f32;
    let width = if ratio > w as f32 / h as f32 { (h as f32 * ratio).ceil() as u32 } else { w as u32 };
    let (rw, rh, px) = render(svg, width)?;
    let (rw, rh) = (rw as usize, rh as usize);
    let (dx, dy) = (rw.saturating_sub(w) / 2, rh.saturating_sub(h) / 2);
    Ok((0..w * h).map(|i| {
        let (x, y) = ((i % w + dx).min(rw - 1), (i / w + dy).min(rh - 1));
        let p = &px[(y * rw + x) * 4..];
        [p[0], p[1], p[2]]
    }).collect())
}

/// Rapport largeur / hauteur du dessin.
pub fn ratio(svg: &str) -> Result<f32> { let (w, h, _) = render(svg, 400)?; Ok(w as f32 / h as f32) }

/// Une partie seule, sur fond transparent, étirée exactement à cette taille (son rapport est déjà le bon).
pub fn cut(svg: &str, w: usize, h: usize) -> Result<Vec<[u8; 4]>> {
    let tree = parse(svg)?;
    let mut pix = tiny_skia::Pixmap::new(w as u32, h as u32).ok_or_else(|| anyhow!("bad size"))?;
    let size = tree.size();
    resvg::render(&tree, tiny_skia::Transform::from_scale(w as f32 / size.width(), h as f32 / size.height()), &mut pix.as_mut());
    Ok(pix.pixels().iter().map(|p| { let c = p.demultiply(); [c.red(), c.green(), c.blue(), c.alpha()] }).collect())
}

/// Noms des groupes `<g id='...'>` posés directement dans l'image : les parties du dessin.
pub fn groups(svg: &str) -> Vec<String> { spans(svg).into_iter().map(|g| g.0).collect() }
/// L'image sans cette partie, et la partie elle-même avec ce qu'il lui faut (définitions et cadre).
pub fn split_group(svg: &str, id: &str) -> Option<(String, String)> {
    let (_, a, b) = spans(svg).into_iter().find(|g| g.0 == id)?;
    let head = &svg[..svg.find('>')? + 1];
    let defs = defs_of(svg);
    Some((format!("{}{}", &svg[..a], &svg[b..]), format!("{head}{defs}{}</svg>", &svg[a..b])))
}

/// Le dessin d'avant avec les groupes de `new` : même nom, il remplace ; nouveau nom, il s'ajoute devant, ou derrière `data-under`.
/// Un groupe vide enlève le sien. Tout le reste ne change pas d'un point.
pub fn merge(old: &str, new: &str, name: &str) -> Result<String> {
    let mut new = tidy(new)?;
    let box_of = |s: &str| attribute(&s[..s.find('>').unwrap_or(0)], "viewBox").map(|v| v.split(|c: char| c == ' ' || c == ',').filter(|x| !x.is_empty()).map(|x| x.parse::<f32>().unwrap_or(0.)).collect::<Vec<_>>());
    if let (Some(a), Some(b)) = (box_of(old), box_of(&new)) { anyhow::ensure!(a == b, "NOT DONE, nothing changed: keep the viewBox of the current picture ({}), so that everything stays in place.", a.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(" ")); }
    // Les dégradés et symboles du nouveau SVG prennent un autre nom : ceux des parties gardées ne bougent pas.
    let tag = (1..).find(|k| !old.contains(&format!("_v{k}"))).unwrap_or(1);
    let defs = defs_of(&new);
    let mut at = 0;
    let mut names = Vec::new();
    while let Some(i) = defs[at..].find(" id=").map(|i| i + at) { if let Some(id) = attribute(&defs[i..], "id") { names.push(id); } at = i + 4; }
    for id in names {
        for (a, b) in [(format!(" id='{id}'"), format!(" id='{id}_v{tag}'")), (format!(" id=\"{id}\""), format!(" id=\"{id}_v{tag}\"")), (format!("url(#{id})"), format!("url(#{id}_v{tag})")), (format!("='#{id}'"), format!("='#{id}_v{tag}'")), (format!("=\"#{id}\""), format!("=\"#{id}_v{tag}\""))] { new = new.replace(&a, &b); }
    }
    let mut out = tidy(old)?;
    let mut parts: Vec<(String, String)> = spans(&new).into_iter().map(|(id, a, b)| (id, new[a..b].to_string())).collect();
    if parts.is_empty() {
        // Des formes sans groupe : elles forment une nouvelle partie.
        let start = new.find('>').map_or(0, |i| i + 1);
        let mut body = new[start..new.rfind("</svg>").unwrap_or(new.len())].to_string();
        while let (Some(i), Some(j)) = (body.find("<defs"), body.find("</defs>")) { if j < i { break; } body.replace_range(i..j + 7, ""); }
        if !body.trim().is_empty() { let id: String = buadive_core::french::fold(name).chars().filter(|c| c.is_ascii_alphanumeric()).collect(); parts.push((if id.is_empty() { "ajout".into() } else { id.clone() }, format!("<g id='{}'>{body}</g>", if id.is_empty() { "ajout" } else { &id }))); }
    }
    let defs = defs_of(&new);
    for (id, part) in parts {
        let now = spans(&out);
        if let Some((_, a, b)) = now.iter().find(|g| g.0 == id) { let (a, b) = (*a, *b); out.replace_range(a..b, &part); continue; }
        let under = attribute(&part[..part.find('>').map_or(part.len(), |i| i + 1)], "data-under").and_then(|u| now.iter().find(|g| g.0 == u).map(|g| g.1));
        let at = under.or_else(|| out.rfind("</svg>")).unwrap_or(out.len());
        out.insert_str(at, &part);
    }
    let head = out.find('>').map_or(0, |i| i + 1);
    out.insert_str(head, &defs);
    parse(&out)?;
    Ok(out)
}
fn defs_of(svg: &str) -> String {
    let (mut out, mut rest) = (String::new(), svg);
    while let Some(i) = rest.find("<defs") { let Some(j) = rest[i..].find("</defs>") else { break }; out += &rest[i..i + j + 7]; rest = &rest[i + j + 7..]; }
    out
}

/// (nom, début, fin) de chaque groupe nommé du premier niveau.
fn spans(svg: &str) -> Vec<(String, usize, usize)> {
    let (mut out, mut depth, mut open) = (Vec::new(), 0i32, None);
    let mut at = svg.find('>').map_or(0, |i| i + 1);
    while let Some(i) = svg[at..].find('<').map(|i| i + at) {
        if svg[i..].starts_with("<!--") { at = svg[i..].find("-->").map_or(svg.len(), |j| i + j + 3); continue; }
        let Some(end) = svg[i..].find('>').map(|j| i + j + 1) else { break };
        let tag = &svg[i..end];
        if tag.starts_with("</") {
            depth -= 1;
            if depth == 0 && let Some((name, start)) = open.take() { out.push((name, start, end)); }
        } else if !tag.ends_with("/>") && !tag.starts_with("<?") && !tag.starts_with("<!") {
            if depth == 0 && tag.starts_with("<g") && let Some(id) = attribute(tag, "id") { open = Some((id, i)); }
            depth += 1;
        }
        at = end;
    }
    out
}
fn attribute(tag: &str, name: &str) -> Option<String> {
    let i = tag.find(&format!(" {name}="))? + name.len() + 2;
    let quote = tag[i..].chars().next().filter(|c| matches!(c, '\'' | '"'))?;
    tag[i + 1..].split(quote).next().map(str::to_string)
}

fn parse(svg: &str) -> Result<usvg::Tree> {
    ensure!(svg.len() <= 200_000, "svg is too long");
    let text = tidy(svg)?;
    let mut opt = usvg::Options { font_family: "Segoe UI".into(), ..Default::default() };
    opt.image_href_resolver.resolve_string = Box::new(|_, _| None);
    if text.contains("<text") { opt.fontdb = fonts(); }
    usvg::Tree::from_str(&text, &opt).map_err(|e| anyhow!("invalid svg: {e}"))
}

/// Rend le SVG sur fond blanc. Aucun fichier ni adresse externe n'est chargé.
pub fn render(svg: &str, width: u32) -> Result<(u32, u32, Vec<u8>)> {
    let tree = parse(svg)?;
    let size = tree.size();
    let width = width.clamp(64, 4_000);
    let scale = width as f32 / size.width();
    let height = ((size.height() * scale).round() as u32).clamp(64, 4_000);
    let mut pix = tiny_skia::Pixmap::new(width, height).ok_or_else(|| anyhow!("bad size"))?;
    pix.fill(tiny_skia::Color::WHITE);
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pix.as_mut());
    Ok((width, height, pix.take()))
}

/// Garde une copie dans les images, au nom du programme.
pub fn keep(name: &str, (w, h, rgba): (u32, u32, &[u8])) -> Result<std::path::PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).ok_or_else(|| anyhow!("no home folder"))?;
    let pictures = std::path::PathBuf::from(home).join("Pictures");
    // Le dossier d'une version d'avant reste où il est, avec ses dessins.
    let dir = pictures.join(buadive_core::brand::NAME);
    std::fs::create_dir_all(&dir)?;
    let slug: String = name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { ' ' }).take(50).collect();
    let slug = if slug.trim().is_empty() { "Dessin" } else { slug.trim() };
    let path = (1..1_000).map(|i| dir.join(if i == 1 { format!("{slug}.png") } else { format!("{slug} {i}.png") })).find(|p| !p.exists())
        .ok_or_else(|| anyhow!("too many drawings with this name"))?;
    let mut pix = tiny_skia::Pixmap::new(w, h).ok_or_else(|| anyhow!("bad size"))?;
    pix.data_mut().copy_from_slice(rgba);
    pix.save_png(&path)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_and_repairs_common_mistakes() {
        let (w, h, px) = render("voici <svg viewBox='0 0 160 90'><defs><linearGradient id='g'><stop stop-color='#f00'/><stop offset='1' stop-color='#00f'/></linearGradient></defs><rect width='160' height='90' fill='url(#g)'/><title>a & b</title></svg> fin", 320).unwrap();
        assert_eq!((w, h, px.len()), (320, 180, 320 * 180 * 4));
        assert!(px[0] > 240 && px[(319 * 4) + 2] > 240);
        assert!(render("<svg viewBox='0 0 10 10'><rect", 100).is_err());
        assert!(render("bonjour", 100).is_err());
    }

    #[test]
    fn never_reads_local_files() {
        let png = std::env::temp_dir().join("custom-dive-secret.png");
        let mut p = tiny_skia::Pixmap::new(10, 10).unwrap();
        p.fill(tiny_skia::Color::BLACK);
        p.save_png(&png).unwrap();
        let (_, _, px) = render(&format!("<svg viewBox='0 0 10 10'><image href='{}' width='10' height='10'/></svg>", png.display()), 64).unwrap();
        assert!(px.iter().all(|v| *v == 255));
        let _ = std::fs::remove_file(png);
    }

    /// Contrôle visuel : SVG_IN=fichier SVG_OUT=image.
    #[test]
    fn preview() {
        let (Ok(i), Ok(o)) = (std::env::var("SVG_IN"), std::env::var("SVG_OUT")) else { return };
        let t = std::time::Instant::now();
        let (w, h, px) = render(&std::fs::read_to_string(i).unwrap(), 1600).unwrap();
        println!("rendu en {} ms", t.elapsed().as_millis());
        let mut p = tiny_skia::Pixmap::new(w, h).unwrap();
        p.data_mut().copy_from_slice(&px);
        p.save_png(o).unwrap();
    }
}
