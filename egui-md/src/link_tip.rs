//! Le tooltip d'un lien survolé : sa cible et un bouton qui l'ouvre.
//!
//! Les blocs signalent le lien sous le pointeur avec [`hover`] pendant qu'ils se dessinent ; [`show`], appelé une
//! fois que tout est dessiné, affiche le tooltip. Il reste ouvert tant que le pointeur est sur le lien, sur le
//! tooltip ou entre les deux, pour qu'on puisse atteindre le bouton.

use crate::State;
use egui::{Context, Id, LayerId, Pos2, Rect};

pub struct LinkTip {
    /// rectangle du lien à l'écran
    pub rect: Rect,
    /// rectangle du tooltip à la frame précédente
    pub tip: Option<Rect>,
    /// adresse (`https://…`, `mailto:…`, `note.md`) ou cible d'un wikilink
    pub target: String,
    pub is_url: bool,
    /// signalé pendant cette frame
    fresh: bool,
}

impl LinkTip {
    /// Le pointeur est sur le lien, sur son tooltip ou sur le passage de l'un à l'autre (pas dans le rectangle
    /// qui englobe les deux : un autre lien à côté du premier n'en fait pas partie)
    fn holds(&self, p: Pos2) -> bool {
        if self.rect.expand(3.0).contains(p) {
            return true;
        }
        let Some(tip) = self.tip else { return false };
        if tip.expand(3.0).contains(p) {
            return true;
        }
        let (x0, x1) = (self.rect.min.x.min(tip.min.x), self.rect.max.x.max(tip.max.x));
        let (y0, y1) = (self.rect.max.y.min(tip.min.y), self.rect.max.y.max(tip.min.y));
        Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1)).expand(3.0).contains(p)
    }
}

/// Le pointeur est sur un lien (à appeler à chaque frame où c'est le cas). Tant qu'il tient le tooltip d'un autre
/// lien (il le traverse pour atteindre le bouton, et le tooltip recouvre souvent la ligne suivante) ce lien-là
/// reste celui du tooltip.
pub fn hover(st: &mut State, pointer: Pos2, rect: Rect, target: String, is_url: bool) {
    if let Some(current) = st.link_tip.as_mut() {
        if (current.target != target || current.rect != rect) && current.holds(pointer) {
            current.fresh = true;
            return;
        }
    }
    let tip = st
        .link_tip
        .as_ref()
        .filter(|t| t.target == target && t.rect == rect)
        .and_then(|t| t.tip);
    st.link_tip = Some(LinkTip { rect, tip, target, is_url, fresh: true });
}

/// Le texte du bouton : écrire un mail, ouvrir une note ou ouvrir le lien
fn label(target: &str, is_url: bool) -> &'static str {
    if is_url && target.to_ascii_lowercase().starts_with("mailto:") {
        "Écrire un mail"
    } else {
        "Ouvrir le lien"
    }
}

/// Dessine le tooltip du lien survolé ; un clic sur son bouton suit le lien comme un clic sur le lien
pub fn show(ctx: &Context, layer: LayerId, st: &mut State) {
    let Some(mut tip) = st.link_tip.take() else { return };
    let pointer: Option<Pos2> = ctx.input(|i| i.pointer.hover_pos());
    if !tip.fresh && !pointer.is_some_and(|p| tip.holds(p)) {
        return;
    }
    tip.fresh = false;
    let mut clicked = false;
    let shown = egui::Tooltip::always_open(ctx.clone(), layer, Id::new("md-link-tip"), tip.rect)
        .gap(2.0)
        .show(|ui| {
            let text: String = tip.target.chars().take(80).collect();
            ui.label(egui::RichText::new(text).small().weak());
            clicked = ui.button(label(&tip.target, tip.is_url)).clicked();
        });
    tip.tip = shown.map(|s| s.response.rect);
    if clicked {
        if tip.is_url {
            st.link_clicked = Some(tip.target.clone());
        } else {
            st.wikilink_clicked = Some(tip.target.clone());
        }
        return; // le tooltip se ferme avec le clic
    }
    st.link_tip = Some(tip);
}
