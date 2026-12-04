//! Sommaire flottant : une pastille ronde qui apparaît quand on a défilé (pour ne pas cacher le début du document, son
//! frontmatter), et qui ouvre la table des matières dans une fenêtre. Le titre actif (le premier visible dans la page)
//! y est mis en avant, et un clic dans la liste défile jusqu'au titre.

use egui::{Align2, Area, Color32, Frame, Id, Order, Pos2, Rect, Sense, Stroke, Ui, Vec2};

use crate::theme::Theme;
use crate::State;

const SIZE: f32 = 34.0;
/// Secondes sans défilement après lesquelles la pastille disparaît (fenêtre fermée).
const HIDE_AFTER: f64 = 1.0;

/// Le titre actif : le premier titre visible dans la zone (`top`..`bottom`), sinon le dernier qui est passé au-dessus.
pub fn active(st: &State, top: f32, bottom: f32) -> Option<usize> {
    let ys: Vec<f32> = st
        .outline
        .iter()
        .map(|e| {
            let block_top = st.rects.get(e.block).map_or(f32::MAX, |r| r.top());
            st.doc_heading_y(e.block, e.rank).unwrap_or(block_top)
        })
        .collect();
    if let Some(i) = ys.iter().position(|y| *y >= top - 1.0 && *y < bottom) {
        return Some(i);
    }
    ys.iter().rposition(|y| *y < top).or(if ys.is_empty() { None } else { Some(0) })
}

pub fn show(ui: &mut Ui, st: &mut State, area: Rect, offset: f32) {
    if st.outline.is_empty() {
        return;
    }
    let th = Theme::from_ui(ui);
    let pill = Rect::from_center_size(Pos2::new(area.right() - SIZE / 2.0 - 14.0, area.top() + SIZE / 2.0 + 10.0), Vec2::splat(SIZE));
    // la pastille paraît quand on défile et disparaît
    // après un moment sans défilement, si la fenêtre est fermée et que la souris n'est pas dessus
    let now = ui.input(|i| i.time);
    if (offset - st.toc_last_offset).abs() > 0.5 {
        st.toc_last_offset = offset;
        st.toc_last_scroll = now;
    }
    if ui.ctx().pointer_hover_pos().is_some_and(|p| pill.contains(p)) {
        st.toc_last_scroll = now;
    }
    let recent = now - st.toc_last_scroll < HIDE_AFTER;
    if !st.toc_open && (!recent) {
        return;
    }
    if !st.toc_open {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64((HIDE_AFTER - (now - st.toc_last_scroll)).max(0.05)));
    }
    let mut clicked_pill = false;
    Area::new(Id::new("md-floating-toc-pill"))
        .order(Order::Foreground)
        .fixed_pos(pill.min)
        .show(ui.ctx(), |ui| {
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(SIZE), Sense::click());
            let fill = if resp.hovered() || st.toc_open { th.accent } else { ui.visuals().window_fill };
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
        st.toc_open = !st.toc_open;
    }
    if !st.toc_open {
        return;
    }
    let act = active(st, area.top(), area.bottom());
    // le titre actif est dans une section repliée : c'est le parent replié (le plus haut) qui est mis en avant
    let shown = act.map(|a| {
        let mut shown = a;
        let mut depth = st.outline[a].depth;
        for j in (0..a).rev() {
            if st.outline[j].depth < depth {
                depth = st.outline[j].depth;
                if st.toc_collapsed.contains(&st.outline[j].index) {
                    shown = j;
                }
            }
        }
        shown
    });
    let mut jump = None;
    let win = Area::new(Id::new("md-floating-toc"))
        .order(Order::Foreground)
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
                        for i in 0..st.outline.len() {
                            let e = st.outline[i].clone();
                            if let Some(d) = skip_deeper_than {
                                if e.depth > d {
                                    continue;
                                }
                                skip_deeper_than = None;
                            }
                            let has_children = st.outline.get(i + 1).is_some_and(|n| n.depth > e.depth);
                            let collapsed = has_children && st.toc_collapsed.contains(&e.index);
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
                                                st.toc_collapsed.remove(&e.index);
                                            } else {
                                                st.toc_collapsed.insert(e.index);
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
                                let key = Id::new("md-floating-toc-last");
                                let last: Option<usize> = ui.ctx().data(|d| d.get_temp(key));
                                if last != Some(i) {
                                    ui.scroll_to_rect(row.response.rect, None);
                                    ui.ctx().data_mut(|d| d.insert_temp(key, i));
                                }
                            }
                            if row.inner.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                jump = Some((e.block, e.rank));
                            }
                        }
                    });
            });
        });
    if let Some((block, rank)) = jump {
        st.scroll_to = Some(block);
        st.scroll_heading = Some(rank);
    }
    // un clic ailleurs referme la fenêtre
    let clicked_out = ui.input(|i| i.pointer.any_click())
        && ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| !win.response.rect.contains(p) && !pill.contains(p));
    if clicked_out {
        st.toc_open = false;
    }
    let _ = Color32::WHITE;
}
