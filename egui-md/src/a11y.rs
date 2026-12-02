//! Noms accessibles (AccessKit) : les lecteurs d'écran lisent ce libellé pour chaque champ.

use egui::{Context, Id};

/// Donne un nom accessible au widget `id` (à appeler après sa création dans la frame).
pub fn label(ctx: &Context, id: Id, text: &str) {
    ctx.accesskit_node_builder(id, |b| b.set_label(text));
}
