//! Un fichier Markdown en PDF, depuis la ligne de commande.
//!
//! ```text
//! cargo run -p egui-md-pdf --example md2pdf -- note.md [sortie.pdf] [--theme light|dark|print] [--page a4|a5|letter…]
//!     [--paysage] [--couverture] [--sommaire[=N]] [--titre "…"] [--auteur "…"] [--taille 15]
//! ```

use std::path::PathBuf;

use egui_md_pdf::{Cover, Geo, Options, Theme};

fn main() {
    let mut args = std::env::args().skip(1);
    let mut input = None;
    let mut output = None;
    let mut o = Options::default();
    let mut landscape = false;
    while let Some(arg) = args.next() {
        let (name, inline) = match arg.split_once('=') {
            Some((n, v)) if arg.starts_with("--") => (n.to_string(), Some(v.to_string())),
            _ => (arg.clone(), None),
        };
        let mut value = |what: &str| inline.clone().or_else(|| args.next()).unwrap_or_else(|| fail(&format!("{name} : {what} attendu")));
        match name.as_str() {
            "--theme" => o.theme = Theme::parse(&value("un thème")).unwrap_or_else(|| fail("thème : light, dark ou print")),
            "--page" => o.geo = Geo::parse(&value("un format")).unwrap_or_else(|| fail("format : a4, a5, a3, letter ou legal")),
            "--paysage" | "--landscape" => landscape = true,
            "--couverture" | "--cover" => o.cover = Some(Cover::default()),
            "--sommaire" | "--toc" => {
                let depth = inline.as_deref().map_or(3, |v| v.parse().unwrap_or_else(|_| fail("--sommaire=N : un niveau")));
                o.toc = Some(("Table des matières".into(), depth));
            }
            "--titre" | "--title" => o.title = Some(value("un titre")),
            "--auteur" | "--author" => o.author = Some(value("un nom")),
            "--taille" | "--size" => o.text_size = Some(value("une taille").parse().unwrap_or_else(|_| fail("--taille : un nombre"))),
            _ if name.starts_with("--") => fail(&format!("option inconnue : {name}")),
            _ if input.is_none() => input = Some(PathBuf::from(arg)),
            _ => output = Some(PathBuf::from(arg)),
        }
    }
    if landscape {
        o.geo = o.geo.landscape();
    }
    let input = input.unwrap_or_else(|| fail("usage : md2pdf note.md [sortie.pdf] [options]"));
    if let (Some(cover), Some(author)) = (o.cover.as_mut(), &o.author) {
        cover.author = Some(author.clone());
    }
    let output = output.unwrap_or_else(|| input.with_extension("pdf"));
    let text = std::fs::read_to_string(&input).unwrap_or_else(|e| fail(&format!("{} : {e}", input.display())));
    let started = std::time::Instant::now();
    let pdf = egui_md_pdf::markdown_to_pdf(&text, input.parent(), &o).unwrap_or_else(|e| fail(&e));
    std::fs::write(&output, &pdf.bytes).unwrap_or_else(|e| fail(&format!("{} : {e}", output.display())));
    println!("{} : {} pages, {} Ko, {:.1} s", output.display(), pdf.pages, pdf.bytes.len() / 1024, started.elapsed().as_secs_f32());
    for (what, n) in pdf.skipped {
        eprintln!("  non dessiné ({n}×) : {what}");
    }
}

fn fail(message: &str) -> ! {
    eprintln!("md2pdf : {message}");
    std::process::exit(1)
}
