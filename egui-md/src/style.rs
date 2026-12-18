//! Styles partagés : couleurs et titres par défaut des callouts, chevron de repli.

use egui::{Color32, Shape, Stroke, Ui, Vec2};


/// Chevron de repli : `⌄` ouvert, `›` replié (deux traits, comme Claude).
pub(crate) fn chevron(ui: &Ui, rect: egui::Rect, open: bool, color: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.28;
    let pts = if open {
        vec![c + Vec2::new(-r, -r * 0.5), c + Vec2::new(0.0, r * 0.5), c + Vec2::new(r, -r * 0.5)]
    } else {
        vec![c + Vec2::new(-r * 0.5, -r), c + Vec2::new(r * 0.5, 0.0), c + Vec2::new(-r * 0.5, r)]
    };
    ui.painter().add(Shape::line(pts, Stroke::new(1.6, color)));
}

pub fn callout_style(ty: &str) -> (Color32, &'static str) {
    let c = Color32::from_rgb;
    match ty.to_lowercase().as_str() {
        "note" => (c(68, 138, 255), "Note"),
        "abstract" | "summary" | "tldr" => (c(0, 176, 255), "Résumé"),
        "info" => (c(0, 184, 212), "Info"),
        "todo" => (c(0, 184, 212), "À faire"),
        "tip" | "hint" | "important" => (c(0, 191, 165), "Astuce"),
        "success" | "check" | "done" => (c(0, 200, 83), "Succès"),
        "question" | "help" | "faq" => (c(100, 221, 23), "Question"),
        "warning" | "caution" | "attention" => (c(255, 145, 0), "Attention"),
        "failure" | "fail" | "missing" => (c(255, 82, 82), "Échec"),
        "danger" | "error" => (c(255, 23, 68), "Danger"),
        "bug" => (c(245, 0, 87), "Bug"),
        "example" => (c(124, 77, 255), "Exemple"),
        "quote" | "cite" => (c(158, 158, 158), "Citation"),
        "details" => (c(158, 158, 158), "Détails"),
        _ => (c(68, 138, 255), "Note"),
    }
}

/// Icône vectorielle d'un type d'admonition (rendu en carte), centrée en `c`, dans un carré de côté `size` : elle ne
/// dépend d'aucune police d'émojis.
pub(crate) fn paint_callout_icon(p: &egui::Painter, c: egui::Pos2, size: f32, ty: &str, color: Color32) {
    use egui::{Align2, FontId, pos2, vec2};
    let r = size * 0.5;
    let st = Stroke::new((size / 10.0).clamp(1.2, 2.0), color);
    let at = |x: f32, y: f32| pos2(c.x + x * r, c.y + y * r);
    let line = |pts: &[(f32, f32)]| {
        p.add(Shape::line(pts.iter().map(|&(x, y)| at(x, y)).collect(), st));
    };
    let glyph = |t: &str, scale: f32| {
        p.text(c, Align2::CENTER_CENTER, t, FontId::proportional(size * scale), color);
    };
    match ty.to_lowercase().as_str() {
        // presse-papiers : cadre et lignes
        "abstract" | "summary" | "tldr" => {
            p.rect_stroke(egui::Rect::from_center_size(c, vec2(1.4 * r, 1.8 * r)), 2.0, st, egui::StrokeKind::Middle);
            for y in [-0.35, 0.05, 0.45] {
                line(&[(-0.4, y), (0.4, y)]);
            }
        }
        // cercle et « i »
        "info" => {
            p.circle_stroke(c, 0.9 * r, st);
            line(&[(0.0, -0.1), (0.0, 0.5)]);
            p.circle_filled(at(0.0, -0.42), st.width * 0.75, color);
        }
        // case cochée
        "todo" => {
            p.rect_stroke(egui::Rect::from_center_size(c, vec2(1.6 * r, 1.6 * r)), 3.0, st, egui::StrokeKind::Middle);
            line(&[(-0.4, 0.0), (-0.1, 0.35), (0.45, -0.35)]);
        }
        // flamme
        "tip" | "hint" | "important" => line(&[(0.0, 0.9), (-0.55, 0.45), (-0.45, -0.1), (-0.1, -0.35), (0.0, -0.9), (0.25, -0.3), (0.5, -0.05), (0.55, 0.45), (0.0, 0.9)]),
        // coche
        "success" | "check" | "done" => line(&[(-0.75, 0.0), (-0.25, 0.55), (0.75, -0.55)]),
        // cercle et « ? »
        "question" | "help" | "faq" => {
            p.circle_stroke(c, 0.9 * r, st);
            glyph("?", 0.75);
        }
        // triangle et « ! »
        "warning" | "caution" | "attention" => {
            line(&[(0.0, -0.85), (0.9, 0.75), (-0.9, 0.75), (0.0, -0.85)]);
            line(&[(0.0, -0.3), (0.0, 0.25)]);
            p.circle_filled(at(0.0, 0.5), st.width * 0.7, color);
        }
        // croix
        "failure" | "fail" | "missing" => {
            line(&[(-0.6, -0.6), (0.6, 0.6)]);
            line(&[(0.6, -0.6), (-0.6, 0.6)]);
        }
        // éclair
        "danger" | "error" => line(&[(0.2, -0.9), (-0.45, 0.1), (0.05, 0.1), (-0.2, 0.9), (0.45, -0.15), (-0.05, -0.15), (0.2, -0.9)]),
        // insecte : corps, tête, pattes
        "bug" => {
            p.add(Shape::ellipse_stroke(at(0.0, 0.15), vec2(0.45 * r, 0.65 * r), st));
            p.circle_stroke(at(0.0, -0.7), 0.22 * r, st);
            for y in [-0.15, 0.2, 0.55] {
                line(&[(-0.45, y), (-0.85, y - 0.1)]);
                line(&[(0.45, y), (0.85, y - 0.1)]);
            }
        }
        // liste
        "example" => {
            for y in [-0.55, 0.0, 0.55] {
                p.circle_filled(at(-0.65, y), st.width * 0.8, color);
                line(&[(-0.3, y), (0.75, y)]);
            }
        }
        // guillemet
        "quote" | "cite" => glyph("\u{201C}", 1.5),
        // triangle (`<details>`)
        "details" => line(&[(-0.35, -0.65), (0.45, 0.0), (-0.35, 0.65), (-0.35, -0.65)]),
        // crayon (note et types inconnus)
        _ => {
            line(&[(-0.7, 0.7), (-0.55, 0.15), (0.35, -0.75), (0.75, -0.35), (-0.15, 0.55), (-0.7, 0.7)]);
            line(&[(0.15, -0.55), (0.55, -0.15)]);
        }
    }
}
