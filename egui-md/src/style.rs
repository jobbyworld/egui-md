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
        _ => (c(68, 138, 255), "Note"),
    }
}
