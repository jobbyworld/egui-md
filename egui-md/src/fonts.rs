//! Polices du texte : un vrai gras et un vrai italique.
//!
//! L'éditeur cherche quatre familles nommées dans les polices d'egui : [`REGULAR`], [`ITALIC`], [`SEMIBOLD`] et
//! [`BOLD`]. Quand elles existent (et que la feuille de style demande [`TextFonts::Bundled`]), le texte s'en sert ;
//! sinon il garde la police proportionnelle de l'hôte, le gras n'est qu'une couleur plus contrastée et l'italique
//! est simulé (glyphes inclinés).
//!
//! Avec la feature `fonts` (par défaut), [`install`] les déclare avec Inter (Rasmus Andersson, SIL OFL 1.1, voir
//! `assets/fonts/LICENSE-Inter.txt`) ; l'éditeur l'appelle de lui-même à son premier affichage. Un hôte peut aussi
//! déclarer ses propres polices sous ces noms : [`install`] ne remplace pas une famille existante.
//!
//! [`TextFonts::Bundled`]: crate::TextFonts::Bundled

use egui::{Context, FontFamily};

/// Famille du texte normal.
pub const REGULAR: &str = "egui-md-regular";
/// Famille de l'italique.
pub const ITALIC: &str = "egui-md-italic";
/// Famille du demi-gras.
pub const SEMIBOLD: &str = "egui-md-semibold";
/// Famille du gras.
pub const BOLD: &str = "egui-md-bold";

/// Les quatre familles, si elles sont toutes déclarées dans les polices du contexte.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Families {
    pub regular: FontFamily,
    pub italic: FontFamily,
    pub semibold: FontFamily,
    pub bold: FontFamily,
    /// empreinte des polices de ces familles : change quand l'hôte en met d'autres ([`set`])
    pub key: u64,
}

impl Families {
    pub(crate) fn of(ctx: &Context) -> Option<Self> {
        use std::hash::{Hash, Hasher};
        let names = [REGULAR, ITALIC, SEMIBOLD, BOLD].map(|n| FontFamily::Name(n.into()));
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let ok = ctx.fonts(|f| {
            names.iter().all(|n| match f.definitions().families.get(n) {
                Some(list) => {
                    list.first().hash(&mut h);
                    true
                }
                None => false,
            })
        });
        let [regular, italic, semibold, bold] = names;
        ok.then(|| Families { regular, italic, semibold, bold, key: h.finish() })
    }
}

/// Une police d'une des quatre familles : son fichier et la graisse voulue (axe `wght` d'une police variable ;
/// sans effet sur une police à graisse fixe).
#[derive(Clone)]
pub struct Face {
    pub data: std::sync::Arc<egui::FontData>,
    pub weight: f32,
}

impl Face {
    pub fn new(data: egui::FontData, weight: f32) -> Self {
        Face { data: std::sync::Arc::new(data), weight }
    }

    /// La police prête pour egui : la graisse fixée sur l'axe `wght` s'il existe.
    fn font_data(&self) -> std::sync::Arc<egui::FontData> {
        let variable = self.data.variation_axes().iter().any(|a| a.tag.to_string() == "wght");
        if !variable {
            return self.data.clone();
        }
        let mut data = (*self.data).clone();
        data.tweak.coords = egui::epaint::text::VariationCoords::new([(*b"wght", self.weight)]);
        std::sync::Arc::new(data)
    }
}

impl std::fmt::Debug for Face {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Face").field("bytes", &self.data.bytes().len()).field("weight", &self.weight).finish()
    }
}

/// Les polices des quatre familles du texte.
#[derive(Clone, Debug)]
pub struct Faces {
    /// nom affiché, qui distingue aussi ces polices des précédentes
    pub label: String,
    pub regular: Face,
    pub italic: Face,
    pub semibold: Face,
    pub bold: Face,
}

impl Faces {
    /// Inter, embarquée avec la feature `fonts`.
    #[cfg(feature = "fonts")]
    pub fn inter() -> Self {
        let face = |bytes: &'static [u8], weight| Face::new(egui::FontData::from_static(bytes), weight);
        Faces {
            label: "Inter".into(),
            regular: face(include_bytes!("../assets/fonts/Inter-Regular.otf"), 400.0),
            italic: face(include_bytes!("../assets/fonts/Inter-Italic.otf"), 400.0),
            semibold: face(include_bytes!("../assets/fonts/Inter-SemiBold.otf"), 600.0),
            bold: face(include_bytes!("../assets/fonts/Inter-Bold.otf"), 700.0),
        }
    }

    /// Une police variable : un fichier droit et un fichier italique, les graisses prises sur l'axe `wght`.
    pub fn variable(label: impl Into<String>, upright: Vec<u8>, italic: Vec<u8>) -> Self {
        let upright = std::sync::Arc::new(egui::FontData::from_owned(upright));
        let face = |data: &std::sync::Arc<egui::FontData>, weight| Face { data: data.clone(), weight };
        Faces {
            label: label.into(),
            regular: face(&upright, 400.0),
            italic: Face::new(egui::FontData::from_owned(italic), 400.0),
            semibold: face(&upright, 600.0),
            bold: face(&upright, 700.0),
        }
    }
}

/// Remplace les polices des quatre familles du texte (chacune suivie des polices proportionnelles de l'hôte).
/// L'éditeur suit le changement à la frame suivante.
pub fn set(ctx: &Context, faces: &Faces) {
    let mut defs = ctx.fonts(|f| f.definitions().clone());
    apply(&mut defs, faces);
    ctx.set_fonts(defs);
}

/// Comme [`set`], sur des définitions de polices que l'hôte complète avant de les donner à egui (un seul
/// `set_fonts` par frame : un second lirait les polices d'avant le premier).
pub fn apply(defs: &mut egui::FontDefinitions, faces: &Faces) {
    let fallback: Vec<String> = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|n| !n.starts_with("egui-md-"))
        .collect();
    for (family, face) in [(REGULAR, &faces.regular), (ITALIC, &faces.italic), (SEMIBOLD, &faces.semibold), (BOLD, &faces.bold)] {
        let name = format!("{family}:{}", faces.label);
        // les polices d'avant de cette famille ne servent plus
        let prefix = format!("{family}:");
        defs.font_data.retain(|k, _| !k.starts_with(&prefix) || *k == name);
        defs.font_data.insert(name.clone(), face.font_data());
        let mut list = vec![name];
        list.extend(fallback.iter().cloned());
        defs.families.insert(FontFamily::Name(family.into()), list);
    }
}

/// Ajoute une police de secours à toutes les familles, juste après leur police principale (une police
/// d'émojis en couleur, par exemple : egui prend chaque caractère dans la première police de la famille qui l'a,
/// et les polices de secours d'egui ont des émojis en noir et blanc). Sans effet si elle y est déjà.
pub fn add_fallback(defs: &mut egui::FontDefinitions, name: &str, data: std::sync::Arc<egui::FontData>) {
    defs.font_data.entry(name.to_owned()).or_insert(data);
    for list in defs.families.values_mut() {
        if !list.iter().any(|n| n == name) {
            list.insert(list.len().min(1), name.to_owned());
        }
    }
}

/// Déclare les familles [`REGULAR`], [`ITALIC`], [`SEMIBOLD`] et [`BOLD`] avec Inter, chacune suivie des polices
/// proportionnelles de l'hôte (émojis, symboles, autres écritures). Sans effet si l'hôte les a déjà déclarées
/// (par exemple avec [`set`]) ; les polices de l'interface ne changent pas.
#[cfg(feature = "fonts")]
pub fn install(ctx: &Context) {
    let names = [REGULAR, ITALIC, SEMIBOLD, BOLD].map(|n| FontFamily::Name(n.into()));
    if !ctx.fonts(|f| names.iter().all(|n| f.definitions().families.contains_key(n))) {
        set(ctx, &Faces::inter());
    }
}

/// Sans la feature `fonts` : rien à déclarer (l'hôte peut déclarer ses propres familles, voir [`set`]).
#[cfg(not(feature = "fonts"))]
pub fn install(_ctx: &Context) {}
