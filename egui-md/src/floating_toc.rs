//! Sommaire flottant : une pastille ronde qui apparaît quand on défile et disparaît un instant après, et qui ouvre la table
//! des matières dans une fenêtre. Le titre actif (le premier visible dans la page) y est mis en avant, un clic dans la liste
//! rend le titre choisi. Indépendant de l'éditeur : il ne connaît que la liste des titres et leur position à l'écran, donc
//! une application qui dessine un texte en plusieurs morceaux peut s'en servir (`FloatingToc::show`).

use std::collections::HashSet;

use egui::{Align2, Area, Frame, Id, Order, Pos2, Rect, Sense, Stroke, Ui, Vec2};

use crate::theme::Theme;

const SIZE: f32 = 34.0;
/// Secondes sans défilement après lesquelles la pastille disparaît (fenêtre fermée).
const HIDE_AFTER: f64 = 1.0;

/// Un titre du sommaire.
#[derive(Debug, Clone, PartialEq)]
pub struct TocItem {
    /// rang du titre dans tout le plan : son identité (pour les sections repliées dans la fenêtre)
    pub index: usize,
    /// profondeur dans le plan (0 pour le titre le plus haut) : de quoi indenter
    pub depth: usize,
    /// « 1 », « 1.2 »…
    pub number: String,
    pub text: String,
    /// position (y) du titre à l'écran, à cette frame
    pub y: f32,
}

/// L'état du sommaire flottant (la fenêtre ouverte, les sections repliées, le dernier défilement).
#[derive(Default)]
pub struct FloatingToc {
    open: bool,
    collapsed: HashSet<usize>,
    last_offset: f32,
    last_scroll: f64,
}

/// Le titre actif : le premier visible dans la zone (`top`..`bottom`), sinon le dernier qui est passé au-dessus.
pub fn active(items: &[TocItem], top: f32, bottom: f32) -> Option<usize> {
    if let Some(i) = items.iter().position(|t| t.y >= top - 1.0 && t.y < bottom) {
        return Some(i);
    }
    items.iter().rposition(|t| t.y < top).or(if items.is_empty() { None } else { Some(0) })
}

impl FloatingToc {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    /// Dessine la pastille (et la fenêtre) sur la zone `area` défilée de `offset`. Rend l'indice, dans `items`, du titre
    /// choisi par un clic.
    pub fn show(&mut self, ui: &mut Ui, area: Rect, offset: f32, items: &[TocItem]) -> Option<usize> {
        if items.is_empty() {
            return None;
        }
        let th = Theme::from_ui(ui);
        let pill = Rect::from_center_size(Pos2::new(area.right() - SIZE / 2.0 - 14.0, area.top() + SIZE / 2.0 + 10.0), Vec2::splat(SIZE));
        // la pastille paraît quand on défile et disparaît après un moment sans défilement, si la fenêtre est fermée et que
        // la souris n'est pas dessus
        let now = ui.input(|i| i.time);
        if (offset - self.last_offset).abs() > 0.5 {
            self.last_offset = offset;
            self.last_scroll = now;
        }
        if ui.ctx().pointer_hover_pos().is_some_and(|p| pill.contains(p)) {
            self.last_scroll = now;
        }
        let recent = now - self.last_scroll < HIDE_AFTER;
        if !self.open && !recent {
            return None;
        }
        if !self.open {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64((HIDE_AFTER - (now - self.last_scroll)).max(0.05)));
        }
        let mut clicked_pill = false;
        let open = self.open;
        Area::new(crate::gid("md-floating-toc-pill"))
            .order(Order::Middle)
            .fixed_pos(pill.min)
            .show(ui.ctx(), |ui| {
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(SIZE), Sense::click());
                let fill = if resp.hovered() || open { th.accent } else { ui.visuals().window_fill };
                ui.painter().circle(rect.center(), SIZE / 2.0, fill, Stroke::new(1.0, th.weak.gamma_multiply(0.6)));
                // trois traits : l'icône d'une liste (aucun glyphe de police)
                for k in [-5.0f32, 0.0, 5.0] {
                    let y = rect.center().y + k;
                    ui.painter().line_segment(
                        [Pos2::new(rect.center().x - 7.0, y), Pos2::new(rect.center().x + 7.0, y)],
                        Stroke::new(1.6, th.strong),
                    );
                }
                clicked_pill = resp.on_hover_text("Sommaire").clicked();
            });
        if clicked_pill {
            self.open = !self.open;
        }
        if !self.open {
            return None;
        }
        let act = active(items, area.top(), area.bottom());
        // le titre actif est dans une section repliée : c'est le parent replié (le plus haut) qui est mis en avant
        let shown = act.map(|a| {
            let mut shown = a;
            let mut depth = items[a].depth;
            for j in (0..a).rev() {
                if items[j].depth < depth {
                    depth = items[j].depth;
                    if self.collapsed.contains(&items[j].index) {
                        shown = j;
                    }
                }
            }
            shown
        });
        let mut jump = None;
        let win = Area::new(crate::gid("md-floating-toc"))
            .order(Order::Middle)
            .pivot(Align2::RIGHT_TOP)
            .fixed_pos(Pos2::new(pill.right(), pill.bottom() + 6.0))
            .show(ui.ctx(), |ui| {
                Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(280.0f32.min(area.width() - 30.0).max(160.0));
                    egui::ScrollArea::vertical()
                        .max_height((area.height() - 70.0).clamp(120.0, 420.0))
                        // la barre de défilement est au bord de la fenêtre, pas au bord du contenu
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            let width = ui.available_width();
                            let mut skip_deeper_than: Option<usize> = None;
                            for (i, e) in items.iter().enumerate() {
                                if let Some(d) = skip_deeper_than {
                                    if e.depth > d {
                                        continue;
                                    }
                                    skip_deeper_than = None;
                                }
                                let has_children = items.get(i + 1).is_some_and(|n| n.depth > e.depth);
                                let collapsed = has_children && self.collapsed.contains(&e.index);
                                if collapsed {
                                    skip_deeper_than = Some(e.depth);
                                }
                                let is_active = shown == Some(i);
                                let bg = ui.painter().add(egui::Shape::Noop);
                                let row = ui.allocate_ui_with_layout(
                                    Vec2::new(width, 0.0),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.set_width(width);
                                        ui.add_space(12.0 * e.depth as f32);
                                        // chevron (dessiné : aucun glyphe de police) pour replier les sous-titres
                                        let (cr, cresp) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::click());
                                        if has_children {
                                            let c = cr.center();
                                            let r = 3.5;
                                            let pts = if collapsed {
                                                vec![c + Vec2::new(-r * 0.6, -r), c + Vec2::new(-r * 0.6, r), c + Vec2::new(r, 0.0)]
                                            } else {
                                                vec![c + Vec2::new(-r, -r * 0.6), c + Vec2::new(r, -r * 0.6), c + Vec2::new(0.0, r)]
                                            };
                                            let col = if cresp.hovered() { th.strong } else { th.weak };
                                            ui.painter().add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
                                            if cresp.clicked() {
                                                if collapsed {
                                                    self.collapsed.remove(&e.index);
                                                } else {
                                                    self.collapsed.insert(e.index);
                                                }
                                            }
                                        }
                                        ui.label(egui::RichText::new(&e.number).small().color(th.weak));
                                        let mut t = egui::RichText::new(&e.text);
                                        if is_active {
                                            t = t.strong().color(th.strong);
                                        }
                                        ui.add(egui::Label::new(t).truncate().sense(Sense::click()))
                                    },
                                );
                                if is_active {
                                    ui.painter().set(bg, egui::Shape::rect_filled(row.response.rect, 3.0, th.sel_fill));
                                    // la liste suit le titre actif quand il change (sans empêcher de la faire défiler à la main)
                                    let key = crate::gid("md-floating-toc-last");
                                    let last: Option<usize> = ui.ctx().data(|d| d.get_temp(key));
                                    if last != Some(i) {
                                        ui.scroll_to_rect(row.response.rect, None);
                                        ui.ctx().data_mut(|d| d.insert_temp(key, i));
                                    }
                                }
                                if row.inner.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    jump = Some(i);
                                }
                            }
                        });
                });
            });
        // un clic ailleurs referme la fenêtre
        let clicked_out = ui.input(|i| i.pointer.any_click())
            && ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| !win.response.rect.contains(p) && !pill.contains(p));
        if clicked_out {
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
    fn the_active_heading_is_the_first_visible_one_else_the_last_above() {
        let items = vec![item(0, -300.0), item(1, -50.0), item(2, 120.0), item(3, 900.0)];
        assert_eq!(active(&items, 0.0, 600.0), Some(2));
        // nothing visible in the zone: the last heading above it
        assert_eq!(active(&items, 0.0, 100.0), Some(1));
        assert_eq!(active(&[], 0.0, 100.0), None);
    }
}
