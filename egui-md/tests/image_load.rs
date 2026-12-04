//! Vérifie que les loaders d'egui_extras chargent bien le logo.svg de la démo (et diagnostique sinon).
use std::time::Duration;

#[test]
fn logo_svg_loads() {
    let ctx = egui::Context::default();
    let uri = format!("file:///{}/examples/logo.svg", env!("CARGO_MANIFEST_DIR").replace('\\', "/"));
    let mut last = String::new();
    for _ in 0..50 {
        let mut out = ctx.run_ui(Default::default(), |ui| {
            egui_extras::install_image_loaders(ui.ctx());
            last = match egui::Image::new(uri.clone())
                .load_for_size(ui.ctx(), egui::vec2(400.0, 560.0))
            {
                Ok(p) => format!("ok: {}", if p.is_ready() { "ready" } else { "pending" }),
                Err(e) => format!("ERR: {e}"),
            };
        });
        out.textures_delta.clear();
        if last.starts_with("ERR") || last == "ok: ready" {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    eprintln!("résultat : {last}");
    assert!(last.starts_with("ok"), "{last}");
}
