//! Sommaire flottant, à la Claude : en haut à gauche de la zone, une petite icône faite d'un trait par titre (plus court
//! pour un titre plus profond), le titre actif (le premier visible dans la page) en couleur. Au survol, la liste des
//! titres s'ouvre à côté ; un clic dans la liste rend le titre choisi, un clic sur l'icône garde la liste ouverte.
//! Indépendant de l'éditeur : il ne connaît que la liste des titres et leur position à l'écran, donc une application qui
//! dessine un texte en plusieurs morceaux peut s'en servir (`FloatingToc::show`).

use egui::{Area, Color32, Frame, Order, Pos2, Rect, Sense, Stroke, Ui, Vec2};

use crate::theme::Theme;

/// Traits au plus dans l'icône : au-delà, ceux autour du titre actif.
const MAX_DASHES: usize = 12;
const DASH_GAP: f32 = 5.0;
const ICON_W: f32 = 18.0;

/// Un titre du sommaire.
#[derive(Debug, Clone, PartialEq)]
pub struct TocItem {
    /// rang du titre dans tout le plan : son identité
    pub index: usize,
    /// profondeur dans le plan (0 pour le titre le plus haut) : de quoi indenter
    pub depth: usize,
    /// « 1 », « 1.2 »…
    pub number: String,
    pub text: String,
    /// position (y) du titre à l'écran, à cette frame
    pub y: f32,
}

/// L'état du sommaire flottant (liste gardée ouverte par un clic, zone de la liste à la dernière frame).
#[derive(Default)]
pub struct FloatingToc {
    open: bool,
    popup: Option<Rect>,
}

/// Le titre actif : le premier visible dans la zone (`top`..`bottom`), sinon le dernier qui est passé au-dessus.
pub fn active(items: &[TocItem], top: f32, bottom: f32) -> Option<usize> {
    if let Some(i) = items.iter().position(|t| t.y >= top - 1.0 && t.y < bottom) {
        return Some(i);
    }
    items.iter().rposition(|t| t.y < top).or(if items.is_empty() { None } else { Some(0) })
}

/// Longueur du trait d'un titre de profondeur `depth`.
fn dash_len(depth: usize) -> f32 {
    [ICON_W, 13.0, 9.0][depth.min(2)]
}

/// Les traits montrés dans l'icône : tous, ou une fenêtre de `MAX_DASHES` autour du titre actif.
fn window(n: usize, act: Option<usize>) -> std::ops::Range<usize> {
    if n <= MAX_DASHES {
        return 0..n;
    }
    let a = act.unwrap_or(0).saturating_sub(MAX_DASHES / 2).min(n - MAX_DASHES);
    a..a + MAX_DASHES
}

impl FloatingToc {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    /// Dessine l'icône (et la liste) sur la zone `area` défilée de `offset`. Rend l'indice, dans `items`, du titre
    /// choisi par un clic.
    pub fn show(&mut self, ui: &mut Ui, area: Rect, _offset: f32, items: &[TocItem]) -> Option<usize> {
        if items.is_empty() {
            self.popup = None;
            return None;
        }
        let th = Theme::from_ui(ui);
        let act = active(items, area.top(), area.bottom());
        let shown = window(items.len(), act);
        let icon_h = shown.len() as f32 * DASH_GAP;
        let icon = Rect::from_min_size(Pos2::new(area.left() + 14.0, area.top() + 16.0), Vec2::new(ICON_W, icon_h));
        let hit = icon.expand(8.0);
        let active_color = th.link;
        let mut clicked_icon = false;
        let hover_icon = Area::new(crate::gid("md-floating-toc-icon"))
            .order(Order::Middle)
            .fixed_pos(hit.min)
            .show(ui.ctx(), |ui| {
                let (rect, resp) = ui.allocate_exact_size(hit.size(), Sense::click());
                if resp.hovered() || self.open {
                    ui.painter().rect_filled(rect, 6.0, th.weak.gamma_multiply(0.12));
                }
                for (k, i) in shown.clone().enumerate() {
                    let y = rect.top() + 8.0 + k as f32 * DASH_GAP + DASH_GAP / 2.0;
                    let x = rect.left() + 8.0;
                    let on = act == Some(i);
                    let color = if on { active_color } else { th.weak.gamma_multiply(0.8) };
                    ui.painter().line_segment([Pos2::new(x, y), Pos2::new(x + dash_len(items[i].depth), y)], Stroke::new(if on { 2.2 } else { 1.6 }, color));
                }
                crate::a11y::label(ui.ctx(), resp.id, "Sommaire");
                clicked_icon = resp.clicked();
                resp.hovered()
            })
            .inner;
        if clicked_icon {
            self.open = !self.open;
        }
        // la liste : au survol de l'icône ou de la liste elle-même, ou gardée ouverte par un clic
        let pointer = ui.ctx().pointer_hover_pos();
        let over_popup = pointer.is_some_and(|p| self.popup.is_some_and(|r| r.expand(6.0).contains(p)));
        if !(self.open || hover_icon || over_popup) {
            self.popup = None;
            return None;
        }
        let mut jump = None;
        let win = Area::new(crate::gid("md-floating-toc"))
            .order(Order::Foreground)
            .fixed_pos(Pos2::new(hit.right() + 2.0, hit.top()))
            .show(ui.ctx(), |ui| {
                Frame::popup(ui.style()).inner_margin(6.0).show(ui, |ui| {
                    ui.set_width(260.0f32.min(area.width() - 60.0).max(160.0));
                    egui::ScrollArea::vertical()
                        .max_height((area.height() - 40.0).clamp(120.0, 460.0))
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            let width = ui.available_width();
                            for (i, e) in items.iter().enumerate() {
                                let on = act == Some(i);
                                let row_h = ui.text_style_height(&egui::TextStyle::Body) + 8.0;
                                let (r, resp) = ui.allocate_exact_size(Vec2::new(width, row_h), Sense::click());
                                if on || resp.hovered() {
                                    let fill = if on { th.weak.gamma_multiply(0.18) } else { th.weak.gamma_multiply(0.1) };
                                    ui.painter().rect_filled(r, 5.0, fill);
                                }
                                // le même trait que dans l'icône, puis le titre
                                let x = r.left() + 8.0 + 6.0 * e.depth.min(3) as f32;
                                let len = dash_len(e.depth) * 0.75;
                                let color = if on { active_color } else { th.weak.gamma_multiply(0.8) };
                                ui.painter().line_segment([Pos2::new(x, r.center().y), Pos2::new(x + len, r.center().y)], Stroke::new(if on { 2.2 } else { 1.6 }, color));
                                let tx = x + len + 8.0;
                                // le numéro automatique (en gris), puis le titre, sur une ligne coupée si besoin
                                let font = egui::FontId::proportional(th.base);
                                let mut job = egui::text::LayoutJob::default();
                                if !e.number.is_empty() {
                                    job.append(&format!("{}  ", e.number), 0.0, egui::TextFormat::simple(font.clone(), th.weak));
                                }
                                job.append(&e.text, 0.0, egui::TextFormat::simple(font, if on { th.strong } else { th.text }));
                                job.wrap = egui::text::TextWrapping::truncate_at_width((r.right() - tx - 6.0).max(20.0));
                                let galley = ui.painter().layout_job(job);
                                ui.painter().galley(Pos2::new(tx, r.center().y - galley.size().y / 2.0), galley, Color32::PLACEHOLDER);
                                if on {
                                    // la liste suit le titre actif quand il change (sans empêcher de la faire défiler à la main)
                                    let key = crate::gid("md-floating-toc-last");
                                    let last: Option<usize> = ui.ctx().data(|d| d.get_temp(key));
                                    if last != Some(i) {
                                        ui.scroll_to_rect(r, None);
                                        ui.ctx().data_mut(|d| d.insert_temp(key, i));
                                    }
                                }
                                crate::a11y::label(ui.ctx(), resp.id, &e.text);
                                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    jump = Some(i);
                                }
                            }
                        });
                });
            });
        self.popup = Some(win.response.rect);
        // un clic ailleurs referme la liste gardée ouverte
        let clicked_out = ui.input(|i| i.pointer.any_click())
            && ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| !win.response.rect.contains(p) && !hit.contains(p));
        if clicked_out || jump.is_some() {
            self.open = false;
        }
        jump
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(index: usize, y: f32) -> TocItem {
        TocItem { index, depth: 0, number: index.to_string(), text: format!("t{index}"), y }
    }

    #[test]
    fn the_icon_shows_a_window_of_dashes_around_the_active_heading() {
        assert_eq!(window(5, Some(3)), 0..5);
        assert_eq!(window(30, Some(0)), 0..MAX_DASHES);
        assert_eq!(window(30, Some(15)), 9..9 + MAX_DASHES);
        assert_eq!(window(30, Some(29)), 30 - MAX_DASHES..30);
    }

    #[test]
    fn the_active_heading_is_the_first_visible_one_else_the_last_above() {
        let items = vec![item(0, -300.0), item(1, -50.0), item(2, 120.0), item(3, 900.0)];
        assert_eq!(active(&items, 0.0, 600.0), Some(2));
        // nothing visible in the zone: the last heading above it
        assert_eq!(active(&items, 0.0, 100.0), Some(1));
        assert_eq!(active(&[], 0.0, 100.0), None);
    }
}
