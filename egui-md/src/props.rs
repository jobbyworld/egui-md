//! Bloc `Frontmatter` : panneau « Propriétés » (à la Obsidian).
//!
//! L'application hôte décrit ses propriétés via [`PropertyHost`] :
//! - `type_of`   : le type d'une propriété (tags, date, liste, choix…),
//! - `editor`    : **son propre widget** pour une propriété (sinon l'éditeur intégré du type),
//! - `format`    : **son formatter** : le texte YAML écrit après `clé:`,
//! - `suggestions`, `known_keys`, `today` : aide à la saisie.
//!
//! Toutes les méthodes ont une implémentation par défaut : on ne surcharge que ce dont on a besoin.

use egui::{Color32, Id, Key, Margin, RichText, TextEdit, Ui};
use md_core::frontmatter::{self as fm, Edit as FmEdit, Value};
use std::collections::HashMap;

#[derive(Clone, PartialEq, Debug)]
pub enum PropType {
    Text,
    Number,
    Checkbox,
    Date,
    DateTime,
    /// liste de mots-clés (`#` retiré, espaces → `-`)
    Tags,
    /// liste de textes
    List,
    /// choix parmi des valeurs
    Select(Vec<String>),
    /// type de l'hôte (« statut », « personne »… ) : seul `PropertyHost::editor` sait l'éditer
    Custom(String),
}

impl PropType {
    /// Type déduit de la valeur quand l'hôte n'en déclare pas.
    pub fn infer(v: &Value) -> PropType {
        match v {
            Value::Number(_) => PropType::Number,
            Value::Bool(_) => PropType::Checkbox,
            Value::Date(_) => PropType::Date,
            Value::DateTime(_) => PropType::DateTime,
            Value::List(_) => PropType::List,
            _ => PropType::Text,
        }
    }

    pub fn is_list(&self) -> bool {
        matches!(self, PropType::Tags | PropType::List)
    }

    /// Valeur d'une propriété qu'on vient de créer.
    pub fn default_value(&self) -> Value {
        match self {
            PropType::Tags | PropType::List => Value::List(vec![]),
            PropType::Checkbox => Value::Bool(false),
            _ => Value::Empty,
        }
    }
}

/// Ce que reçoit l'éditeur d'une propriété.
pub struct PropCtx<'a> {
    pub key: &'a str,
    pub ty: &'a PropType,
    /// id unique de cette propriété dans ce document (à utiliser pour les widgets de l'hôte)
    pub id: Id,
    pub read_only: bool,
    /// largeur conseillée pour l'éditeur
    pub width: f32,
    pub suggestions: &'a [String],
    /// rendu du panneau demandé par la feuille de style
    pub look: crate::PropertiesLook,
}

pub trait PropertyHost {
    /// Type de la propriété `key` (valeur actuelle `value`). Défaut : déduit de la valeur.
    fn type_of(&self, _key: &str, value: &Value) -> PropType {
        PropType::infer(value)
    }

    /// Widget de l'hôte pour cette propriété. `None` : on utilise l'éditeur intégré du type ;
    /// `Some(changed)` : l'hôte l'a dessiné, `changed` dit si `value` a été modifiée.
    fn editor(&self, _ui: &mut Ui, _cx: &PropCtx<'_>, _value: &mut Value) -> Option<bool> {
        None
    }

    /// Formatter : le texte écrit après `key:` dans le YAML (voir `md_core::frontmatter::apply_with`).
    /// `None` : formatage par défaut. Exemple : dates entre guillemets, tags en `[a, b]`, casse imposée.
    fn format(&self, _key: &str, _ty: &PropType, _value: &Value) -> Option<String> {
        None
    }

    /// Propositions d'autocomplétion (tags, valeurs de liste…).
    fn suggestions(&self, _key: &str, _ty: &PropType) -> Vec<String> {
        vec![]
    }

    /// Propriétés connues du « vault » (proposées à l'ajout) avec leur type.
    fn known_keys(&self) -> Vec<(String, PropType)> {
        vec![]
    }

    /// Date du jour `AAAA-MM-JJ` (fuseau local) : active le bouton « aujourd'hui » des dates.
    fn today(&self) -> Option<String> {
        None
    }
}

/// Hôte le plus simple : une table `clé → type`.
#[derive(Default, Clone)]
pub struct TypeMap(pub HashMap<String, PropType>);

impl PropertyHost for TypeMap {
    fn type_of(&self, key: &str, value: &Value) -> PropType {
        self.0
            .get(key)
            .cloned()
            .unwrap_or_else(|| PropType::infer(value))
    }

    fn known_keys(&self) -> Vec<(String, PropType)> {
        let mut v: Vec<_> = self.0.iter().map(|(k, t)| (k.clone(), t.clone())).collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    }
}

/// Types qu'on choisit dans le menu d'une propriété (le choix et les types de l'hôte se déclarent par l'hôte).
pub(crate) const CHOOSABLE: [PropType; 7] =
    [PropType::Text, PropType::Number, PropType::Checkbox, PropType::Date, PropType::DateTime, PropType::Tags, PropType::List];

/// Hôte avec des types imposés par-dessus : ceux choisis dans le panneau (menu d'une propriété) ou donnés par
/// `MarkdownEditor::set_property_types`.
pub(crate) struct Layered {
    pub types: HashMap<String, PropType>,
    pub inner: std::rc::Rc<dyn PropertyHost>,
}

impl PropertyHost for Layered {
    fn type_of(&self, key: &str, value: &Value) -> PropType {
        self.types.get(key).cloned().unwrap_or_else(|| self.inner.type_of(key, value))
    }
    fn editor(&self, ui: &mut Ui, cx: &PropCtx<'_>, value: &mut Value) -> Option<bool> {
        self.inner.editor(ui, cx, value)
    }
    fn format(&self, key: &str, ty: &PropType, value: &Value) -> Option<String> {
        self.inner.format(key, ty, value)
    }
    fn suggestions(&self, key: &str, ty: &PropType) -> Vec<String> {
        self.inner.suggestions(key, ty)
    }
    fn known_keys(&self) -> Vec<(String, PropType)> {
        let mut v: Vec<(String, PropType)> = self.inner.known_keys().into_iter().filter(|(k, _)| !self.types.contains_key(k)).collect();
        v.extend(self.types.iter().map(|(k, t)| (k.clone(), t.clone())));
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    }
    fn today(&self) -> Option<String> {
        self.inner.today()
    }
}

/// Valeur ramenée au type : permet d'éditer une propriété dont la valeur ne correspond pas au type déclaré.
fn coerce(v: &Value, ty: &PropType) -> Value {
    match ty {
        PropType::Text => match v {
            Value::List(items) => Value::Text(items.join(", ")),
            Value::Number(_) | Value::Bool(_) | Value::Date(_) | Value::DateTime(_) => Value::Text(v.to_text()),
            other => other.clone(),
        },
        PropType::Tags | PropType::List => match v {
            Value::List(_) => v.clone(),
            other => Value::List(other.to_list()),
        },
        PropType::Number => match v {
            Value::Number(_) | Value::Empty => v.clone(),
            other => other
                .to_text()
                .trim()
                .parse::<f64>()
                .map(Value::Number)
                .unwrap_or_else(|_| other.clone()),
        },
        PropType::Checkbox => match v {
            Value::Bool(_) => v.clone(),
            Value::Text(t) if t.eq_ignore_ascii_case("true") => Value::Bool(true),
            Value::Text(t) if t.eq_ignore_ascii_case("false") => Value::Bool(false),
            Value::Empty => Value::Bool(false),
            other => other.clone(),
        },
        PropType::Date => match v {
            Value::Text(t) if fm::is_date(t) => Value::Date(t.clone()),
            other => other.clone(),
        },
        PropType::DateTime => match v {
            Value::Text(t) if fm::is_datetime(t) => Value::DateTime(t.clone()),
            other => other.clone(),
        },
        _ => v.clone(),
    }
}

/// `AAAA-MM-JJ` (ou `JJ/MM/AAAA`, `J.M.AAAA`) valide → texte ISO ; vide → `""` ; sinon `None`.
fn normalize_date(s: &str, datetime: bool) -> Option<String> {
    fn ymd_ok(y: i32, m: u32, d: u32) -> bool {
        let dim = match m {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
            2 => 28,
            _ => return false,
        };
        (1..=dim).contains(&d)
    }
    fn iso_ok(s: &str) -> bool {
        fm::is_date(s)
            && ymd_ok(
                s[..4].parse().unwrap_or(0),
                s[5..7].parse().unwrap_or(0),
                s[8..10].parse().unwrap_or(0),
            )
    }
    let s = s.trim();
    if s.is_empty() {
        return Some(String::new());
    }
    if datetime {
        let h: u32 = s.get(11..13)?.parse().ok()?;
        let m: u32 = s.get(14..16)?.parse().ok()?;
        return (fm::is_datetime(s) && iso_ok(&s[..10]) && h < 24 && m < 60).then(|| s.to_string());
    }
    if iso_ok(s) {
        return Some(s.to_string());
    }
    let parts: Vec<&str> = s.split(['/', '.']).collect();
    if let [d, m, y] = parts[..] {
        if y.len() == 4 && (1..=2).contains(&d.len()) && (1..=2).contains(&m.len()) {
            let (y, m, d): (i32, u32, u32) = (y.parse().ok()?, m.parse().ok()?, d.parse().ok()?);
            if ymd_ok(y, m, d) {
                return Some(format!("{y:04}-{m:02}-{d:02}"));
            }
        }
    }
    None
}

fn clean_tag(s: &str) -> String {
    s.trim()
        .trim_start_matches('#')
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-")
}

// ---------------------------------------------------------------- éditeurs intégrés

fn temp_buf(ui: &Ui, id: Id, init: impl FnOnce() -> String) -> String {
    ui.data_mut(|d| d.get_temp::<String>(id))
        .unwrap_or_else(init)
}

fn builtin_editor(ui: &mut Ui, cx: &PropCtx<'_>, value: &mut Value) -> bool {
    let ro = cx.read_only;
    match cx.ty {
        PropType::Checkbox => {
            let mut b = matches!(value, Value::Bool(true));
            let rc = ui.add_enabled(!ro, egui::Checkbox::without_text(&mut b));
            crate::a11y::label(ui.ctx(), rc.id, "Valeur oui/non");
            if rc.changed() {
                *value = Value::Bool(b);
                return true;
            }
            false
        }
        PropType::Number => {
            let id = cx.id.with("num");
            let mut s = temp_buf(ui, id, || value.to_text());
            let r = ui.add(
                TextEdit::singleline(&mut s)
                    .id(id)
                    .desired_width(cx.width.min(160.0))
                    .frame(egui::Frame::NONE)
                    .interactive(!ro),
            );
            crate::a11y::label(ui.ctx(), id, "Valeur numérique");
            // validité évaluée sur le texte *après* la frappe de cette frame
            let t = s.trim().replace(',', ".");
            let ok = t.is_empty() || t.parse::<f64>().is_ok();
            if !ok {
                ui.painter().hline(
                    r.rect.x_range(),
                    r.rect.bottom(),
                    egui::Stroke::new(1.5, Color32::from_rgb(230, 90, 90)),
                );
            }
            let mut changed = false;
            if r.changed() && ok {
                *value = if t.is_empty() {
                    Value::Empty
                } else {
                    Value::Number(t.parse().unwrap())
                };
                changed = true;
            }
            store_temp(ui, id, &r, s);
            changed
        }
        PropType::Date | PropType::DateTime => {
            let dt = *cx.ty == PropType::DateTime;
            let id = cx.id.with("date");
            let mut s = temp_buf(ui, id, || value.to_text());
            let hint = if dt {
                "AAAA-MM-JJTHH:MM"
            } else {
                "AAAA-MM-JJ  ou  JJ/MM/AAAA"
            };
            let r = ui.add(
                TextEdit::singleline(&mut s)
                    .id(id)
                    .hint_text(hint)
                    .desired_width(190.0)
                    .frame(egui::Frame::NONE)
                    .interactive(!ro),
            );
            crate::a11y::label(ui.ctx(), id, "Date");
            // la validité est évaluée sur le texte *après* la frappe de cette frame
            let norm = normalize_date(&s, dt);
            if norm.is_none() {
                let y = r.rect.bottom();
                ui.painter().hline(
                    r.rect.x_range(),
                    y,
                    egui::Stroke::new(1.5, Color32::from_rgb(230, 90, 90)),
                );
            }
            let set = |s: &str, value: &mut Value| {
                *value = if s.is_empty() {
                    Value::Empty
                } else if dt {
                    Value::DateTime(s.to_string())
                } else {
                    Value::Date(s.to_string())
                };
            };
            let mut changed = false;
            if r.changed() {
                if let Some(n) = norm {
                    set(&n, value);
                    s = n;
                    changed = true;
                }
            }
            if !ro && !dt {
                if let Some(t) = ui
                    .ctx()
                    .data(|d| d.get_temp::<String>(Id::new("mdprop-today")))
                {
                    if ui.small_button("auj.").clicked() {
                        s = t;
                        set(&s, value);
                        changed = true;
                    }
                }
            }
            store_temp(ui, id, &r, s);
            changed
        }
        PropType::Tags | PropType::List => {
            let mut items = value.to_list();
            if chips(ui, cx, &mut items) {
                *value = Value::List(items);
                return true;
            }
            false
        }
        PropType::Select(options) => {
            let cur = value.to_text();
            let mut changed = false;
            ui.add_enabled_ui(!ro, |ui| {
                egui::ComboBox::from_id_salt(cx.id.with("sel"))
                    .selected_text(if cur.is_empty() {
                        "—".to_string()
                    } else {
                        cur.clone()
                    })
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(cur.is_empty(), "—").clicked() {
                            *value = Value::Empty;
                            changed = true;
                        }
                        for o in options {
                            if ui.selectable_label(&cur == o, o).clicked() {
                                *value = Value::Text(o.clone());
                                changed = true;
                            }
                        }
                    });
            });
            changed
        }
        PropType::Text | PropType::Custom(_) => {
            let mut s = value.to_text();
            let r = ui.add(
                TextEdit::singleline(&mut s)
                    .desired_width(cx.width)
                    .frame(egui::Frame::NONE)
                    .interactive(!ro),
            );
            crate::a11y::label(ui.ctx(), r.id, "Valeur de la propriété");
            if r.changed() {
                *value = if s.is_empty() {
                    Value::Empty
                } else {
                    Value::Text(s)
                };
                return true;
            }
            false
        }
    }
}

/// Le pointeur était-il sur la zone notée à la frame d'avant (`remember_rect`) ? De quoi montrer un bouton au survol
/// d'une ligne sans changer sa mise en page.
fn hovered_last_frame(ui: &Ui, id: Id) -> bool {
    let r: Option<egui::Rect> = ui.data(|d| d.get_temp(id.with("hover-rect")));
    r.is_some_and(|r| ui.rect_contains_pointer(r))
}

fn remember_rect(ui: &Ui, id: Id, r: egui::Rect) {
    ui.data_mut(|d| d.insert_temp(id.with("hover-rect"), r));
}

/// Garde le texte en cours de saisie tant que le champ a le focus (évite de le réécrire à chaque frame).
fn store_temp(ui: &Ui, id: Id, r: &egui::Response, s: String) {
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, s));
    } else {
        ui.data_mut(|d| d.remove::<String>(id));
    }
}

/// Étiquettes (tags / listes) : × pour retirer, saisie + Entrée ou virgule pour ajouter, suggestions.
fn chips(ui: &mut Ui, cx: &PropCtx<'_>, items: &mut Vec<String>) -> bool {
    let tags = *cx.ty == PropType::Tags;
    let ro = cx.read_only;
    let mut changed = false;
    let in_id = cx.id.with("chip-in");
    let mut buf: String = ui.data_mut(|d| d.get_temp(in_id)).unwrap_or_default();
    let clean = |s: &str| {
        if tags {
            clean_tag(s)
        } else {
            s.trim().to_string()
        }
    };
    ui.vertical(|ui| {
        ui.horizontal_wrapped(|ui| {
            let mut remove = None;
            let th = crate::theme::Theme::from_ui(ui);
            for (i, it) in items.iter().enumerate() {
                // pastille discrète (police à chasse fixe, coins peu arrondis) ; le × ne paraît qu'au survol
                let cid = cx.id.with(("chip", i));
                let hovered = !ro && hovered_last_frame(ui, cid);
                let grid = cx.look == crate::PropertiesLook::Grid;
                // grille (Rustidian) : étiquettes teintées de l'accent, autres éléments en texte simple
                let frame = if grid {
                    egui::Frame::new()
                        .fill(if tags { th.link.gamma_multiply(0.09) } else { Color32::TRANSPARENT })
                        .corner_radius(6.0)
                        .inner_margin(if tags { Margin::symmetric(8, 2) } else { Margin::symmetric(2, 2) })
                } else {
                    egui::Frame::new().fill(th.block_bg).stroke(egui::Stroke::new(1.0, th.border)).corner_radius(4.0).inner_margin(Margin::symmetric(6, 1))
                };
                let r = frame
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        let text = if grid {
                            RichText::new(it.clone()).size(th.base).color(if tags { th.link } else { th.text })
                        } else {
                            RichText::new(if tags { format!("#{it}") } else { it.clone() }).monospace().size(th.base * 0.85).color(th.text)
                        };
                        ui.label(text);
                        if !ro
                            && ui
                                .add_visible(hovered, egui::Button::new(RichText::new("×").small()).frame(false))
                                .on_hover_text("Retirer")
                                .clicked()
                        {
                            remove = Some(i);
                        }
                    });
                remember_rect(ui, cid, r.response.rect);
            }
            if let Some(i) = remove {
                items.remove(i);
                changed = true;
            }
            if !ro {
                let r = ui.add(
                    TextEdit::singleline(&mut buf)
                        .id(in_id)
                        .hint_text(RichText::new("+").color(ui.visuals().weak_text_color()))
                        .desired_width(90.0)
                        .frame(egui::Frame::NONE),
                );
                crate::a11y::label(ui.ctx(), in_id, "Ajouter un élément");
                let commit_enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                let comma = buf.ends_with(',');
                if commit_enter || comma {
                    let t = clean(buf.trim_end_matches(','));
                    if !t.is_empty() && !items.contains(&t) {
                        items.push(t);
                        changed = true;
                    }
                    buf.clear();
                    if commit_enter {
                        r.request_focus();
                    }
                } else if r.has_focus()
                    && buf.is_empty()
                    && ui.input(|i| i.key_pressed(Key::Backspace))
                    && !items.is_empty()
                    && r.gained_focus() == false
                {
                    // Retour arrière sur champ vide : retire la dernière étiquette (une fois par appui)
                    if ui.input(|i| {
                        i.events.iter().any(|e| {
                            matches!(
                                e,
                                egui::Event::Key {
                                    key: Key::Backspace,
                                    pressed: true,
                                    repeat: false,
                                    ..
                                }
                            )
                        })
                    }) {
                        items.pop();
                        changed = true;
                    }
                }
                if r.has_focus() || !buf.is_empty() {
                    ui.data_mut(|d| d.insert_temp(in_id, buf.clone()));
                } else {
                    ui.data_mut(|d| d.remove::<String>(in_id));
                }
            }
        });
        if !ro && !buf.is_empty() {
            let q = buf.to_lowercase();
            let sugg: Vec<&String> = cx
                .suggestions
                .iter()
                .filter(|s| s.to_lowercase().contains(&q) && !items.contains(s))
                .take(6)
                .collect();
            if !sugg.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for s in sugg {
                        if ui.small_button(s).clicked() {
                            items.push(clean(s));
                            changed = true;
                            ui.data_mut(|d| d.remove::<String>(in_id));
                        }
                    }
                });
            }
        }
    });
    changed
}

// ---------------------------------------------------------------- panneau


/// Paramètres du panneau « Propriétés ».
pub(crate) struct Panel<'a> {
    pub th: &'a crate::theme::Theme,
    pub read_only: bool,
    pub host: std::rc::Rc<dyn PropertyHost>,
    /// id de base (état des champs)
    pub id: Id,
    pub open: &'a mut bool,
    /// bascule formulaire / source YAML (absente : pas de bouton)
    pub raw: Option<&'a mut bool>,
    pub error: &'a mut Option<String>,
    /// type choisi dans le menu d'une propriété (clic sur son icône, clic droit sur sa ligne)
    pub type_change: &'a mut Option<(String, PropType)>,
    /// mettre le focus sur le champ « ajouter une propriété » (menu « Ajouter une propriété »)
    pub focus_add: bool,
}

/// Menu d'une propriété (`Some(clé)`) ou du panneau (`None`), ouvert en `pos`.
#[derive(Clone)]
struct PropMenu {
    key: Option<String>,
    pos: egui::Pos2,
}

/// Panneau des propriétés d'un frontmatter (`source` = bloc `---…---`) ; renvoie la nouvelle source si
/// une propriété a été modifiée. `raw_edit` dessine l'éditeur de la source YAML en mode « source ».
pub(crate) fn panel(ui: &mut Ui, p: Panel<'_>, source: &str, raw_edit: &mut dyn FnMut(&mut Ui)) -> Option<String> {
    let parsed = fm::read(source);
    let th = p.th;
    let ro = p.read_only;
    let host = p.host.clone();
    if let Some(t) = host.today() {
        ui.data_mut(|d| d.insert_temp(Id::new("mdprop-today"), t));
    }
    let raw_mode = p.raw.as_deref().copied().unwrap_or(false);
    if p.focus_add && !ro {
        *p.open = true;
    }
    let mut focus_add = p.focus_add && !ro;
    let open = *p.open;
    let menu_id = p.id.with("menu");
    let mut menu: Option<PropMenu> = ui.data(|d| d.get_temp(menu_id));
    let secondary = !ro && ui.input(|i| i.pointer.secondary_clicked());
    let pointer = ui.input(|i| i.pointer.interact_pos());
    let base = p.id;
    let mut edits: Vec<FmEdit> = vec![];
    let mut raw_toggle = false;
    let has_raw = p.raw.is_some();
    // à la Claude : pas de boîte, des lignes « nom | valeur » et un trait fin dessous. Ouvert, le chevron de repli est
    // à droite sur ce trait (au survol) ; replié, il reste une ligne « Propriétés (n) » et son chevron à droite.
    let grid = th.sheet.properties == crate::PropertiesLook::Grid;
    let panel_id = base.with("panel");
    let panel_hovered = hovered_last_frame(ui, panel_id);
    let shown = egui::Frame::new()
        .inner_margin(Margin { left: 0, right: 0, top: 2, bottom: 10 })
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            if grid {
                ui.add_space(4.0);
            }
            if !open || has_raw || grid {
            ui.horizontal(|ui| {
                // grille : un titre « Propriétés » toujours là, qui replie le panneau
                let title = if grid {
                    RichText::new("Propriétés").size(th.base).color(th.text)
                } else {
                    RichText::new(format!("Propriétés ({})", parsed.entries.len())).color(th.weak)
                };
                let lresp = ui.add(egui::Label::new(title).sense(egui::Sense::click()));
                let left = th.sheet.fold_side == crate::FoldSide::Left;
                if left {
                    // comme les titres : le chevron dans la marge de gauche, au survol du panneau quand c'est ouvert,
                    // toujours là quand c'est replié
                    let hit = egui::Rect::from_center_size(egui::pos2(lresp.rect.left() - 13.0, lresp.rect.center().y), egui::vec2(18.0, 18.0));
                    let cresp = ui.interact(hit, base.with("fold-left"), egui::Sense::click());
                    if !open || panel_hovered || cresp.hovered() || lresp.hovered() {
                        crate::style::chevron(ui, hit.shrink(3.0), open, if cresp.hovered() || lresp.hovered() { th.strong } else { th.weak });
                    }
                    crate::a11y::label(ui.ctx(), cresp.id, if open { "Replier les propriétés" } else { "Déplier les propriétés" });
                    if cresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() || lresp.clicked() {
                        *p.open = !open;
                    }
                }
                // le chevron à droite (la marge de gauche est celle du sommaire flottant)
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if !left {
                        let (cr, cresp) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::click());
                        crate::style::chevron(ui, cr, open, if cresp.hovered() || lresp.hovered() { th.strong } else { th.weak });
                        crate::a11y::label(ui.ctx(), cresp.id, if open { "Replier les propriétés" } else { "Déplier les propriétés" });
                        if cresp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() || lresp.clicked() {
                            *p.open = !open;
                        }
                    }
                    if has_raw {
                        let label = if raw_mode { "formulaire" } else { "source YAML" };
                        if ui.small_button(label).clicked() {
                            raw_toggle = true;
                        }
                    }
                });
            });
            }
            if !open {
                return;
            }
            if raw_mode {
                raw_edit(ui);
                return;
            }
            if let Some(w) = parsed.warnings.first() {
                ui.label(
                    RichText::new(w)
                        .small()
                        .color(Color32::from_rgb(230, 150, 60)),
                );
            }
            if let Some(e) = &*p.error {
                ui.label(
                    RichText::new(e)
                        .small()
                        .color(Color32::from_rgb(230, 90, 90)),
                );
            }
            let key_w = if grid { 136.0 } else { 130.0 };
            let icon_w = if grid { 22.0 } else { 0.0 };
            let del_w = 28.0;
            let gap = ui.spacing().item_spacing.x;
            if grid {
                ui.add_space(4.0);
                ui.spacing_mut().item_spacing.y = 4.0;
            }
            // lignes pleine largeur : [icône du type] clé | valeur (le reste) | corbeille
            let full = ui.available_width();
            let val_w = (full - icon_w - key_w - del_w - 2.0 * gap - if grid { gap } else { 0.0 }).max(140.0);
            for (i, e) in parsed.entries.iter().enumerate() {
                let pid = base.with(i);
                let row_hovered = hovered_last_frame(ui, pid.with("row"));
                let row = ui.horizontal_top(|ui| {
                    // grille : l'icône du type de la propriété
                    if grid {
                        let ty = host.type_of(&e.key, &e.value);
                        let h = ui.fonts_mut(|f| f.row_height(&th.text_font(th.base, crate::Weight::Regular, false).0));
                        let sense = if ro { egui::Sense::hover() } else { egui::Sense::click() };
                        let (r, resp) = ui.allocate_exact_size(egui::vec2(icon_w, h), sense);
                        paint_type_icon(ui.painter(), r.center(), (th.base * 0.95).min(h), &ty, if resp.hovered() && !ro { th.strong } else { th.weak });
                        crate::a11y::label(ui.ctx(), resp.id, &format!("Type de {} : {}", e.key, type_name(&ty)));
                        let resp = if ro { resp } else { resp.on_hover_cursor(egui::CursorIcon::PointingHand) };
                        if resp.on_hover_text(format!("{} — cliquer pour changer le type", type_name(&ty))).clicked() {
                            menu = Some(PropMenu { key: Some(e.key.clone()), pos: r.left_bottom() });
                        }
                    }
                    // nom (renommage validé à la perte du focus)
                    ui.allocate_ui(egui::vec2(key_w, 0.0), |ui| {
                        ui.set_width(key_w);
                        let kid = pid.with("key");
                        let mut kbuf = temp_buf(ui, kid, || e.key.clone());
                        let color = if e.duplicate {
                            Color32::from_rgb(230, 150, 60)
                        } else {
                            th.weak
                        };
                        let kr = ui.add(
                            TextEdit::singleline(&mut kbuf)
                                .id(kid)
                                .desired_width(key_w)
                                .interactive(!ro)
                                .frame(egui::Frame::NONE)
                                .font(th.text_font(if grid { th.base } else { th.base * 0.87 }, crate::Weight::Regular, false).0)
                                .text_color(color),
                        );
                        crate::a11y::label(ui.ctx(), kid, "Nom de la propriété");
                        if kr.lost_focus() {
                            if kbuf != e.key && !kbuf.trim().is_empty() {
                                edits.push(FmEdit::Rename {
                                    from: e.key.clone(),
                                    to: kbuf.trim().to_string(),
                                });
                            }
                            ui.data_mut(|d| d.remove::<String>(kid));
                        } else {
                            store_temp(ui, kid, &kr, kbuf);
                        }
                    });
                    // valeur : occupe toute la largeur restante (les pastilles passent à la ligne dedans)
                    ui.allocate_ui(egui::vec2(val_w, 0.0), |ui| {
                        ui.set_width(val_w);
                        if e.duplicate {
                            ui.label(RichText::new("doublon ignoré").small().color(th.weak));
                            return;
                        }
                        if let Value::Raw(raw) = &e.value {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(raw.lines().next().unwrap_or("").to_string())
                                        .monospace()
                                        .color(th.weak),
                                );
                                ui.label(
                                    RichText::new("(valeur complexe : source YAML)")
                                        .small()
                                        .color(th.weak),
                                );
                            });
                            return;
                        }
                        let ty = host.type_of(&e.key, &e.value);
                        let sugg = host.suggestions(&e.key, &ty);
                        let pc = PropCtx {
                            key: &e.key,
                            ty: &ty,
                            id: pid,
                            read_only: ro,
                            width: val_w,
                            suggestions: &sugg,
                            look: th.sheet.properties,
                        };
                        let mut v = coerce(&e.value, &ty);
                        let changed = match host.editor(ui, &pc, &mut v) {
                            Some(c) => c,
                            None => builtin_editor(ui, &pc, &mut v),
                        };
                        if changed {
                            edits.push(FmEdit::Set {
                                key: e.key.clone(),
                                value: v,
                            });
                        }
                    });
                    // suppression : au survol de la ligne
                    if !ro
                        && ui
                            .add_visible(row_hovered, egui::Button::new(RichText::new("🗑").color(th.weak)).frame(false))
                            .on_hover_text("Supprimer la propriété")
                            .clicked()
                    {
                        edits.push(FmEdit::Remove { key: e.key.clone() });
                    }
                });
                remember_rect(ui, pid.with("row"), row.response.rect);
                // clic droit sur la ligne : le menu de la propriété (type, suppression)
                if secondary && pointer.is_some_and(|q| row.response.rect.contains(q)) {
                    menu = pointer.map(|pos| PropMenu { key: Some(e.key.clone()), pos });
                }
            }
            if !ro {
                add_row(ui, base.with("add"), &host, &parsed, &mut edits, panel_hovered, std::mem::take(&mut focus_add));
            }
        });
    remember_rect(ui, panel_id, shown.response.rect);
    let r = shown.response.rect;
    // clic droit ailleurs dans le panneau : son menu (ajouter une propriété)
    // (une ligne visée a déjà ouvert le sien à cette position)
    if secondary
        && let Some(q) = pointer.filter(|q| r.contains(*q))
        && !menu.as_ref().is_some_and(|m| m.pos == q)
    {
        menu = Some(PropMenu { key: None, pos: q });
    }
    if let Some(m) = menu.clone() {
        let value = m.key.as_ref().and_then(|k| parsed.get(k)).map(|e| e.value.clone());
        let cur = m.key.as_ref().map(|k| host.type_of(k, value.as_ref().unwrap_or(&Value::Empty)));
        let mut close = false;
        let area = egui::Area::new(menu_id).order(egui::Order::Foreground).constrain(true).fixed_pos(m.pos).show(ui.ctx(), |ui| {
            egui::Frame::menu(ui.style()).show(ui, |ui| {
                ui.set_min_width(170.0);
                ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                    if let (Some(key), Some(cur)) = (&m.key, &cur) {
                        ui.label(RichText::new("Type").small().color(th.weak));
                        for ty in CHOOSABLE {
                            let r = ui.selectable_label(*cur == ty, format!("       {}", type_name(&ty)));
                            paint_type_icon(ui.painter(), egui::pos2(r.rect.min.x + 12.0, r.rect.center().y), 12.0, &ty, th.text);
                            if r.clicked() {
                                if *cur != ty {
                                    *p.type_change = Some((key.clone(), ty.clone()));
                                    if let Some(v) = value.as_ref().filter(|v| !matches!(v, Value::Raw(_))) {
                                        let nv = coerce(v, &ty);
                                        let nv = if nv == *v && matches!(nv, Value::Empty) { ty.default_value() } else { nv };
                                        if nv != *v {
                                            edits.push(FmEdit::Set { key: key.clone(), value: nv });
                                        }
                                    }
                                }
                                close = true;
                            }
                        }
                        ui.separator();
                        if ui.selectable_label(false, "       Supprimer la propriété").clicked() {
                            edits.push(FmEdit::Remove { key: key.clone() });
                            close = true;
                        }
                        ui.separator();
                    }
                    if ui.selectable_label(false, "       Ajouter une propriété").clicked() {
                        *p.open = true;
                        ui.ctx().memory_mut(|mem| mem.request_focus(base.with("add")));
                        close = true;
                    }
                });
            });
        });
        let outside = ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|q| !area.response.rect.contains(q)));
        let reopened = ui.input(|i| i.pointer.secondary_clicked());
        if close || ui.input(|i| i.key_pressed(Key::Escape)) || (outside && !reopened) {
            menu = None;
        }
    }
    ui.data_mut(|d| match &menu {
        Some(m) => {
            d.insert_temp(menu_id, m.clone());
        }
        None => {
            d.remove::<PropMenu>(menu_id);
        }
    });
    if !grid {
        ui.painter().hline(r.x_range(), r.bottom() - 0.5, egui::Stroke::new(1.0, th.border));
    }
    // ouvert : le chevron de repli à droite, sur le trait du bas (au survol du panneau) ; la grille se replie par
    // son titre
    if open && !has_raw && !grid {
        let hit = egui::Rect::from_center_size(egui::pos2(r.right() - 9.0, r.bottom() - 0.5), egui::vec2(18.0, 18.0));
        let cr = ui.interact(hit, base.with("fold"), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        crate::a11y::label(ui.ctx(), cr.id, "Replier les propriétés");
        if panel_hovered || cr.hovered() {
            ui.painter().rect_filled(hit.shrink2(egui::vec2(1.0, 4.0)), 0.0, ui.visuals().panel_fill);
            crate::style::chevron(ui, hit.shrink(3.0), true, if cr.hovered() { th.strong } else { th.weak });
        }
        if cr.on_hover_text("Replier les propriétés").clicked() {
            *p.open = false;
        }
    }

    if raw_toggle && let Some(r) = p.raw {
        *r = !*r;
    }
    if edits.is_empty() {
        return None;
    }
    let fmt = |k: &str, v: &Value| host.format(k, &host.type_of(k, v), v);
    match fm::apply_with(source, &edits, &fmt) {
        Ok(new_source) => {
            *p.error = None;
            Some(new_source)
        }
        Err(e) => {
            *p.error = Some(e.to_string());
            None
        }
    }
}

/// Nom d'un type de propriété (bulle de l'icône).
fn type_name(ty: &PropType) -> String {
    match ty {
        PropType::Text => "Texte".into(),
        PropType::Number => "Nombre".into(),
        PropType::Checkbox => "Case à cocher".into(),
        PropType::Date => "Date".into(),
        PropType::DateTime => "Date et heure".into(),
        PropType::Tags => "Étiquettes".into(),
        PropType::List => "Liste".into(),
        PropType::Select(_) => "Choix".into(),
        PropType::Custom(name) => name.clone(),
    }
}

/// Icône vectorielle d'un type de propriété, centrée en `c` dans un carré de côté `size`.
fn paint_type_icon(p: &egui::Painter, c: egui::Pos2, size: f32, ty: &PropType, color: Color32) {
    use egui::{Shape, Stroke, pos2, vec2};
    let r = size * 0.5;
    let st = Stroke::new(1.3, color);
    let at = |x: f32, y: f32| pos2(c.x + x * r, c.y + y * r);
    let line = |pts: &[(f32, f32)]| {
        p.add(Shape::line(pts.iter().map(|&(x, y)| at(x, y)).collect(), st));
    };
    match ty {
        // lignes de texte
        PropType::Text | PropType::Custom(_) => {
            line(&[(-0.65, -0.5), (0.65, -0.5)]);
            line(&[(-0.65, 0.0), (0.65, 0.0)]);
            line(&[(-0.65, 0.5), (0.2, 0.5)]);
        }
        // dièse
        PropType::Number => {
            line(&[(-0.2, -0.7), (-0.35, 0.7)]);
            line(&[(0.35, -0.7), (0.2, 0.7)]);
            line(&[(-0.65, -0.25), (0.7, -0.25)]);
            line(&[(-0.7, 0.25), (0.65, 0.25)]);
        }
        // case cochée
        PropType::Checkbox => {
            p.rect_stroke(egui::Rect::from_center_size(c, vec2(1.4 * r, 1.4 * r)), 3.0, st, egui::StrokeKind::Middle);
            line(&[(-0.35, 0.0), (-0.1, 0.3), (0.38, -0.3)]);
        }
        // calendrier (avec une aiguille pour date et heure)
        PropType::Date | PropType::DateTime => {
            p.rect_stroke(egui::Rect::from_center_size(at(0.0, 0.1), vec2(1.4 * r, 1.3 * r)), 2.0, st, egui::StrokeKind::Middle);
            line(&[(-0.7, -0.2), (0.7, -0.2)]);
            line(&[(-0.35, -0.8), (-0.35, -0.45)]);
            line(&[(0.35, -0.8), (0.35, -0.45)]);
            if *ty == PropType::DateTime {
                line(&[(0.0, 0.15), (0.0, 0.4), (0.25, 0.4)]);
            }
        }
        // étiquette
        PropType::Tags => {
            line(&[(-0.7, -0.7), (0.05, -0.7), (0.75, 0.0), (0.05, 0.7), (-0.7, -0.05), (-0.7, -0.7)]);
            p.circle_filled(at(-0.3, -0.3), 1.4, color);
        }
        // liste à puces
        PropType::List => {
            for y in [-0.55, 0.0, 0.55] {
                p.circle_filled(at(-0.6, y), 1.3, color);
                line(&[(-0.25, y), (0.7, y)]);
            }
        }
        // liste déroulante
        PropType::Select(_) => {
            p.circle_stroke(c, 0.75 * r, st);
            line(&[(-0.3, -0.1), (0.0, 0.2), (0.3, -0.1)]);
        }
    }
}

/// Ligne « ajouter une propriété » : nom + Entrée, ou clic sur une propriété connue.
fn add_row(ui: &mut Ui, id: Id, host: &std::rc::Rc<dyn PropertyHost>, parsed: &fm::Frontmatter, edits: &mut Vec<FmEdit>, panel_hovered: bool, focus: bool) {
    let mut buf: String = ui.data_mut(|d| d.get_temp(id)).unwrap_or_default();
    // le focus demandé est redemandé quelques frames, jusqu'à ce qu'il tienne (la frame du menu peut le reprendre)
    let want_id = id.with("want-focus");
    let mut want: u8 = if focus { 5 } else { ui.data(|d| d.get_temp(want_id)).unwrap_or(0) };
    if want > 0 && ui.memory(|m| m.has_focus(id)) && !focus {
        want = 0;
    }
    if want > 0 {
        ui.memory_mut(|m| m.request_focus(id));
        want -= 1;
    }
    ui.data_mut(|d| d.insert_temp(want_id, want));
    // discrète : paraît au survol du panneau (sa place reste réservée, rien ne bouge)
    let visible = panel_hovered || !buf.is_empty() || ui.memory(|m| m.has_focus(id));
    ui.horizontal_wrapped(|ui| {
        let r = ui.add_visible(
            visible,
            TextEdit::singleline(&mut buf)
                .id(id)
                .hint_text(RichText::new("+ ajouter une propriété").color(ui.visuals().weak_text_color()))
                .frame(egui::Frame::NONE)
                .desired_width(180.0),
        );
        crate::a11y::label(ui.ctx(), id, "Nouvelle propriété");
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let key = buf.trim().to_string();
        if enter && !key.is_empty() && parsed.get(&key).is_none() {
            let ty = host.type_of(&key, &Value::Empty);
            edits.push(FmEdit::Set {
                key,
                value: ty.default_value(),
            });
            buf.clear();
        }
        if !visible {
            return;
        }
        let q = buf.to_lowercase();
        let cands: Vec<(String, PropType)> = host
            .known_keys()
            .into_iter()
            .filter(|(k, _)| parsed.get(k).is_none())
            .filter(|(k, _)| q.is_empty() || k.to_lowercase().contains(&q))
            .take(8)
            .collect();
        for (k, ty) in cands {
            if ui.small_button(&k).clicked() {
                edits.push(FmEdit::Set {
                    key: k,
                    value: ty.default_value(),
                });
                buf.clear();
            }
        }
    });
    if buf.is_empty() {
        ui.data_mut(|d| d.remove::<String>(id));
    } else {
        ui.data_mut(|d| d.insert_temp(id, buf));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coerce_to_declared_type() {
        assert_eq!(
            coerce(&Value::Text("a, b".into()), &PropType::Tags),
            Value::List(vec!["a".into(), "b".into()])
        );
        assert_eq!(
            coerce(&Value::Text("12".into()), &PropType::Number),
            Value::Number(12.0)
        );
        assert_eq!(
            coerce(&Value::Text("x".into()), &PropType::Number),
            Value::Text("x".into())
        );
        assert_eq!(
            coerce(&Value::Empty, &PropType::Checkbox),
            Value::Bool(false)
        );
        assert_eq!(
            coerce(&Value::Text("2024-05-06".into()), &PropType::Date),
            Value::Date("2024-05-06".into())
        );
    }

    #[test]
    fn date_normalization() {
        assert_eq!(
            normalize_date("2025-03-01", false).as_deref(),
            Some("2025-03-01")
        );
        assert_eq!(
            normalize_date("1/2/2025", false).as_deref(),
            Some("2025-02-01")
        );
        assert_eq!(
            normalize_date("31.12.2024", false).as_deref(),
            Some("2024-12-31")
        );
        assert_eq!(normalize_date("", false).as_deref(), Some(""));
        assert_eq!(normalize_date("2025-02-30", false), None);
        assert_eq!(
            normalize_date("2024-02-29", false).as_deref(),
            Some("2024-02-29")
        );
        assert_eq!(normalize_date("2023-02-29", false), None);
        assert_eq!(normalize_date("2025-03-0", false), None);
        assert_eq!(normalize_date("1/2/25", false), None);
        assert_eq!(
            normalize_date("2025-03-01T10:30", true).as_deref(),
            Some("2025-03-01T10:30")
        );
        assert_eq!(normalize_date("2025-03-01T25:30", true), None);
        assert_eq!(normalize_date("2025-03-01", true), None);
    }

    #[test]
    fn tags_are_cleaned() {
        assert_eq!(clean_tag("  #mon tag "), "mon-tag");
        assert_eq!(clean_tag("##x"), "x");
    }

    #[test]
    fn type_map_host() {
        let mut m = TypeMap::default();
        m.0.insert("tags".into(), PropType::Tags);
        assert_eq!(m.type_of("tags", &Value::Empty), PropType::Tags);
        assert_eq!(m.type_of("n", &Value::Number(1.0)), PropType::Number);
        assert_eq!(m.known_keys().len(), 1);
        assert_eq!(PropType::Tags.default_value(), Value::List(vec![]));
    }
}
