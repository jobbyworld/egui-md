//! La fenêtre « Tâche » : toutes les options d'une tâche à la Obsidian sans en connaître la syntaxe — état, priorité,
//! dates dites en français (« demain », « vendredi », « dans 2 semaines ») ou choisies dans un calendrier, récurrence
//! en champs, dépendances choisies parmi les tâches du document (leur 🆔 est créé s'il manque), et la ligne qui en
//! sort. Ouverte sur un seul champ (clic sur une pastille 📅, 🔁…), elle est compacte : « Toutes les options… »
//! la déplie.

use eframe::egui::{self, Button, Color32, RichText};
use egui_md::model::dates::{MONTHS, human_day, parse_human_date};
use egui_md::model::taskdraft::new_id;
use egui_md::model::tasks::{STATUSES, StatusKind, days_from_civil, civil_from_days, format_date, parse_date, weekday};
use egui_md::{Command, MarkdownEditor, Priority, Repeat, RepeatUnit, TaskDraft, TaskField};

const DATES: [(TaskField, &str, &str); 3] =
    [(TaskField::Due, "📅", "Échéance"), (TaskField::Scheduled, "⏳", "Prévue le"), (TaskField::Start, "🛫", "Début")];

/// Une tâche du document qu'on peut choisir comme dépendance.
struct Other {
    /// un octet de sa ligne (sa case)
    at: usize,
    text: String,
    id: Option<String>,
    draft: Option<TaskDraft>,
}

pub struct Dialog {
    draft: TaskDraft,
    /// le caret était sur une tâche : on la modifie
    editing: bool,
    today: i64,
    /// saisie libre de chaque date (même ordre que `DATES`)
    inputs: [String; 3],
    calendar: Option<(usize, i64)>,
    repeat_on: bool,
    repeat: Repeat,
    /// la règle d'origine, gardée si elle n'est pas comprise par les champs
    raw_rule: Option<String>,
    others: Vec<Other>,
    /// identifiants déjà pris
    taken: Vec<String>,
    /// seulement ce champ (fenêtre compacte)
    only: Option<TaskField>,
    focus: Option<TaskField>,
    first_frame: bool,
}

fn priority_label(p: Option<Priority>) -> &'static str {
    match p {
        None => "Aucune",
        Some(Priority::Highest) => "🔺 La plus haute",
        Some(Priority::High) => "⏫ Haute",
        Some(Priority::Medium) => "🔼 Moyenne",
        Some(Priority::Low) => "🔽 Basse",
        Some(Priority::Lowest) => "⏬ La plus basse",
    }
}

/// Le texte qui, saisi, redonne cette date : son nom (« Demain », « vendredi prochain ») s'il la redonne, sinon
/// `AAAA-MM-JJ`.
fn input_of(iso: Option<&str>, today: i64) -> String {
    let Some(d) = iso.and_then(parse_date) else { return iso.unwrap_or_default().to_string() };
    let h = human_day(d, today);
    if parse_human_date(&h, today) == Some(d) { h } else { format_date(d) }
}

impl Dialog {
    /// `draft` : la tâche de la ligne du caret (modifiée) ou `None` (une nouvelle) ; `field` : n'ouvrir que ce champ.
    pub fn new(ed: &mut MarkdownEditor, draft: Option<TaskDraft>, field: Option<TaskField>) -> Self {
        let today = ed.today().and_then(|t| parse_date(&t)).unwrap_or_else(|| {
            let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            (secs / 86_400) as i64
        });
        let editing = draft.is_some();
        let draft = draft.unwrap_or_default();
        let inputs = DATES.map(|(f, _, _)| input_of(draft.date(f), today));
        let parsed = draft.recurrence.as_deref().and_then(Repeat::parse);
        let caret_line = ed.task().map(|t| t.to_line());
        let mut others = vec![];
        let mut taken = vec![];
        for t in ed.tasks() {
            let id = t.get(TaskField::Id).map(str::to_string);
            if let Some(id) = &id {
                taken.push(id.clone());
            }
            let line = &ed.text()[t.range.clone()];
            // la tâche éditée elle-même n'est pas une dépendance possible
            if editing && caret_line.as_deref() == Some(line) {
                continue;
            }
            if !matches!(t.kind(), StatusKind::Todo | StatusKind::InProgress) && !draft.depends_on.iter().any(|d| Some(d) == id.as_ref()) {
                continue;
            }
            others.push(Other { at: t.checkbox, text: t.text.clone(), id, draft: TaskDraft::parse(line) });
        }
        // le champ de la pastille cliquée : une priorité se règle comme les autres
        let only = field.map(|f| if matches!(f, TaskField::Priority(_)) { TaskField::Priority(Priority::Medium) } else { f });
        Self {
            repeat_on: draft.recurrence.is_some(),
            repeat: parsed.unwrap_or_default(),
            raw_rule: if parsed.is_none() { draft.recurrence.clone() } else { None },
            draft,
            editing,
            today,
            inputs,
            calendar: None,
            others,
            taken,
            only,
            focus: field,
            first_frame: true,
        }
    }

    fn shows(&self, f: TaskField) -> bool {
        match self.only {
            None => true,
            Some(TaskField::Priority(_)) => matches!(f, TaskField::Priority(_)),
            Some(o) => o == f,
        }
    }

    /// Les dates saisies, comprises (`Ok`) ou non (`Err` : le champ).
    fn dates(&self) -> Result<[Option<String>; 3], usize> {
        let mut out: [Option<String>; 3] = Default::default();
        for (k, input) in self.inputs.iter().enumerate() {
            let t = input.trim();
            if t.is_empty() {
                continue;
            }
            out[k] = Some(format_date(parse_human_date(t, self.today).ok_or(k)?));
        }
        Ok(out)
    }

    /// La tâche telle que la fenêtre la montre.
    fn result(&self) -> Option<TaskDraft> {
        let mut d = self.draft.clone();
        let dates = self.dates().ok()?;
        for (k, (f, _, _)) in DATES.iter().enumerate() {
            d.set_date(*f, dates[k].clone());
        }
        d.recurrence = if !self.repeat_on {
            None
        } else {
            Some(self.raw_rule.clone().unwrap_or_else(|| self.repeat.to_rule()))
        };
        Some(d)
    }

    /// `None` : toujours ouverte ; `Some(false)` : annulée ; `Some(true)` : écrite dans l'éditeur.
    pub fn show(&mut self, ctx: &egui::Context, ed: &mut MarkdownEditor) -> Option<bool> {
        let mut answer = None;
        let title = match (self.only, self.editing) {
            (Some(TaskField::Recurrence), _) => "Récurrence",
            (Some(TaskField::DependsOn | TaskField::Id), _) => "Dépendances",
            (Some(TaskField::Priority(_)), _) => "Priorité",
            (Some(TaskField::Due), _) => "Échéance",
            (Some(TaskField::Scheduled), _) => "Prévue le",
            (Some(TaskField::Start), _) => "Début",
            (Some(_), _) => "Dates",
            (None, true) => "Modifier la tâche",
            (None, false) => "Nouvelle tâche",
        };
        let modal = egui::Modal::new(egui::Id::unique("task-dialog")).show(ctx, |ui| {
            ui.set_width(if self.only.is_some() { 400.0 } else { 500.0 });
            ui.heading(title);
            ui.add_space(8.0);
            egui::ScrollArea::vertical().max_height(ctx.content_rect().height() - 220.0).show(ui, |ui| {
                if self.only.is_none() {
                    self.text_and_status(ui);
                    ui.add_space(10.0);
                }
                if self.shows(TaskField::Priority(Priority::Medium)) {
                    self.priority(ui);
                    ui.add_space(10.0);
                }
                if DATES.iter().any(|(f, _, _)| self.shows(*f)) {
                    self.date_rows(ui);
                    ui.add_space(10.0);
                }
                if self.shows(TaskField::Recurrence) {
                    self.recurrence(ui);
                    ui.add_space(10.0);
                }
                if self.shows(TaskField::DependsOn) || self.shows(TaskField::Id) {
                    self.dependencies(ui);
                    ui.add_space(10.0);
                }
            });
            let result = self.result();
            egui::Frame::new().fill(ui.visuals().extreme_bg_color).corner_radius(6).inner_margin(8).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let line = result.as_ref().map_or_else(|| "date non comprise".to_string(), TaskDraft::to_line);
                ui.add(egui::Label::new(RichText::new(line.trim_start()).monospace().size(12.0)).wrap());
            });
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if self.only.is_some() && ui.link("Toutes les options…").clicked() {
                    self.only = None;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let ok = if self.editing { "Enregistrer" } else { "Insérer" };
                    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.command);
                    let b = ui.add_enabled(result.is_some(), Button::new(ok).fill(ui.visuals().selection.bg_fill));
                    if (b.clicked() || enter) && let Some(r) = result {
                        self.apply(ed, r);
                        answer = Some(true);
                    }
                    if ui.button("Annuler").clicked() {
                        answer = Some(false);
                    }
                });
            });
        });
        self.first_frame = false;
        if answer.is_none() && modal.should_close() {
            answer = Some(false);
        }
        answer
    }

    /// Écrit la tâche, et le 🆔 des tâches choisies comme dépendances qui n'en avaient pas.
    fn apply(&mut self, ed: &mut MarkdownEditor, r: TaskDraft) {
        for o in &mut self.others {
            let Some(id) = &o.id else { continue };
            if !r.depends_on.contains(id) {
                continue;
            }
            if let Some(mut d) = o.draft.clone()
                && d.id.as_deref() != Some(id)
            {
                d.id = Some(id.clone());
                ed.run(Command::SetTaskAt(o.at, d));
            }
        }
        ed.run(Command::SetTask(r));
    }

    fn text_and_status(&mut self, ui: &mut egui::Ui) {
        let te = ui.add(
            egui::TextEdit::singleline(&mut self.draft.text)
                .hint_text("Ce qu'il faut faire — #étiquette @personne")
                .desired_width(f32::INFINITY),
        );
        if self.first_frame && self.focus.is_none() {
            te.request_focus();
        }
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("État").weak());
            for s in STATUSES {
                ui.selectable_value(&mut self.draft.status, s.symbol, s.name);
            }
        });
    }

    fn priority(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Priorité").weak());
            for p in [None, Some(Priority::Highest), Some(Priority::High), Some(Priority::Medium), Some(Priority::Low), Some(Priority::Lowest)] {
                ui.selectable_value(&mut self.draft.priority, p, priority_label(p));
            }
        });
    }

    fn date_rows(&mut self, ui: &mut egui::Ui) {
        let today = self.today;
        egui::Grid::new("task-dates").num_columns(3).spacing([10.0, 8.0]).show(ui, |ui| {
            for (k, (f, emoji, label)) in DATES.iter().enumerate() {
                if !self.shows(*f) {
                    continue;
                }
                ui.label(format!("{emoji} {label}"));
                let field = ui.add_sized([170.0, 22.0], egui::TextEdit::singleline(&mut self.inputs[k]).hint_text("demain, vendredi, 12/03…"));
                if self.first_frame && self.focus == Some(*f) {
                    field.request_focus();
                }
                ui.horizontal(|ui| {
                    let t = self.inputs[k].trim().to_string();
                    let parsed = parse_human_date(&t, today);
                    if !t.is_empty() {
                        match parsed {
                            Some(d) => ui.label(RichText::new(format!("{} · {}", human_day(d, today), format_date(d))).weak().small()),
                            None => ui.label(RichText::new("pas comprise").color(Color32::from_rgb(220, 80, 70)).small()),
                        };
                    }
                    let cal = Button::new("📆").frame_when_inactive(false);
                    if ui.add(cal).on_hover_text("Calendrier").clicked() {
                        let month = parsed.unwrap_or(today);
                        self.calendar = if self.calendar.is_some_and(|c| c.0 == k) { None } else { Some((k, month)) };
                    }
                    if !t.is_empty() && ui.add(Button::new("×").frame_when_inactive(false)).on_hover_text("Retirer").clicked() {
                        self.inputs[k].clear();
                    }
                });
                ui.end_row();
            }
        });
        // le calendrier d'une date, sous la grille
        if let Some((k, month)) = self.calendar {
            let chosen = parse_human_date(self.inputs[k].trim(), today);
            let mut month = month;
            ui.horizontal(|ui| {
                ui.add_space(24.0);
                if let Some(d) = calendar(ui, &mut month, chosen, today) {
                    self.inputs[k] = input_of(Some(&format_date(d)), today);
                    self.calendar = None;
                } else {
                    self.calendar = Some((k, month));
                }
            });
        }
        if self.only.is_none() {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Échéance :").weak().small());
                for (label, d) in [("Aujourd'hui", today), ("Demain", today + 1), ("Dans une semaine", today + 7), ("Fin du mois", end_of_month(today))] {
                    if ui.small_button(label).clicked() {
                        self.inputs[0] = input_of(Some(&format_date(d)), today);
                    }
                }
            });
        }
    }

    fn recurrence(&mut self, ui: &mut egui::Ui) {
        ui.checkbox(&mut self.repeat_on, "🔁 Se répète");
        if !self.repeat_on {
            return;
        }
        if let Some(raw) = self.raw_rule.clone() {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Règle gardée telle quelle : {raw}")).weak());
                if ui.small_button("La remplacer").clicked() {
                    self.raw_rule = None;
                }
            });
            return;
        }
        let r = &mut self.repeat;
        ui.horizontal(|ui| {
            ui.add_space(22.0);
            ui.label("Tous les");
            if r.unit != RepeatUnit::Weekday {
                ui.add(egui::DragValue::new(&mut r.n).range(1..=99));
            }
            egui::ComboBox::from_id_salt("repeat-unit")
                .selected_text(match r.unit {
                    RepeatUnit::Day => "jours",
                    RepeatUnit::Weekday => "jours ouvrés",
                    RepeatUnit::Week => "semaines",
                    RepeatUnit::Month => "mois",
                    RepeatUnit::Year => "ans",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut r.unit, RepeatUnit::Day, "jours");
                    ui.selectable_value(&mut r.unit, RepeatUnit::Weekday, "jours ouvrés (lun.–ven.)");
                    ui.selectable_value(&mut r.unit, RepeatUnit::Week, "semaines");
                    ui.selectable_value(&mut r.unit, RepeatUnit::Month, "mois");
                    ui.selectable_value(&mut r.unit, RepeatUnit::Year, "ans");
                });
        });
        match r.unit {
            RepeatUnit::Week => {
                ui.horizontal(|ui| {
                    ui.add_space(22.0);
                    ui.label(RichText::new("le").weak());
                    for (i, d) in ["lun", "mar", "mer", "jeu", "ven", "sam", "dim"].iter().enumerate() {
                        let on = r.days & (1 << i) != 0;
                        if ui.selectable_label(on, *d).clicked() {
                            r.days ^= 1 << i;
                        }
                    }
                });
            }
            RepeatUnit::Month => {
                ui.horizontal(|ui| {
                    ui.add_space(22.0);
                    ui.selectable_value(&mut r.month_day, None, "le même jour");
                    let mut k = r.month_day.filter(|k| *k > 0).unwrap_or(1);
                    let fixed = r.month_day.is_some_and(|k| k > 0);
                    if ui.selectable_label(fixed, "le").clicked() {
                        r.month_day = Some(k);
                    }
                    if ui.add_enabled(fixed, egui::DragValue::new(&mut k).range(1..=31)).changed() {
                        r.month_day = Some(k);
                    }
                    ui.selectable_value(&mut r.month_day, Some(0), "le dernier jour");
                });
            }
            _ => {}
        }
        ui.horizontal(|ui| {
            ui.add_space(22.0);
            ui.checkbox(&mut r.when_done, "à compter du jour où elle est faite");
        });
        ui.horizontal(|ui| {
            ui.add_space(22.0);
            ui.label(RichText::new(r.describe()).italics());
        });
        if self.inputs.iter().all(|i| i.trim().is_empty()) {
            ui.horizontal(|ui| {
                ui.add_space(22.0);
                ui.label(RichText::new("Donnez-lui une date : la prochaine occurrence se calcule à partir d'elle.").weak().small());
            });
        }
    }

    fn dependencies(&mut self, ui: &mut egui::Ui) {
        ui.label("⛔ Dépend de");
        if self.others.is_empty() {
            ui.label(RichText::new("Aucune autre tâche ouverte dans le document.").weak().small());
        }
        let seed = self.draft.text.len() as u64 * 31 + self.today as u64;
        egui::ScrollArea::vertical().id_salt("deps").max_height(150.0).show(ui, |ui| {
            for o in &mut self.others {
                let on = o.id.as_ref().is_some_and(|id| self.draft.depends_on.contains(id));
                let mut checked = on;
                let label = match &o.id {
                    Some(id) => format!("{}  ·  🆔 {id}", o.text),
                    None => o.text.clone(),
                };
                if ui.checkbox(&mut checked, label).changed() {
                    if checked {
                        let id = o.id.get_or_insert_with(|| {
                            let id = new_id(seed + o.at as u64, &self.taken);
                            self.taken.push(id.clone());
                            id
                        });
                        self.draft.depends_on.push(id.clone());
                    } else if let Some(id) = &o.id {
                        self.draft.depends_on.retain(|d| d != id);
                    }
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label("🆔 Identifiant de cette tâche");
            let mut id = self.draft.id.clone().unwrap_or_default();
            if ui.add(egui::TextEdit::singleline(&mut id).desired_width(90.0).hint_text("aucun")).changed() {
                self.draft.id = Some(id.trim().to_string()).filter(|s| !s.is_empty());
            }
            if self.draft.id.is_none() && ui.small_button("Créer").clicked() {
                self.draft.id = Some(new_id(seed, &self.taken));
            }
        });
    }
}

fn end_of_month(d: i64) -> i64 {
    let (y, m, _) = civil_from_days(d);
    let next = if m == 12 { days_from_civil(y + 1, 1, 1) } else { days_from_civil(y, m + 1, 1) };
    next - 1
}

/// Un mois en grille (lundi en premier) ; `month` : un jour du mois montré (‹ › le change). Rend le jour cliqué.
fn calendar(ui: &mut egui::Ui, month: &mut i64, chosen: Option<i64>, today: i64) -> Option<i64> {
    let (y, m, _) = civil_from_days(*month);
    let first = days_from_civil(y, m, 1);
    let len = end_of_month(first) - first + 1;
    let mut picked = None;
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.vertical(|ui| {
        ui.horizontal(|ui| {
            if ui.small_button("‹").clicked() {
                *month = first - 1;
            }
            ui.label(RichText::new(format!("{} {y}", MONTHS[m as usize - 1])).strong());
            if ui.small_button("›").clicked() {
                *month = first + len;
            }
        });
        egui::Grid::new(("cal", y, m)).spacing([2.0, 2.0]).show(ui, |ui| {
            for d in ["L", "M", "M", "J", "V", "S", "D"] {
                ui.add_sized([26.0, 14.0], egui::Label::new(RichText::new(d).weak().small()));
            }
            ui.end_row();
            let lead = weekday(first) as i64;
            for _ in 0..lead {
                ui.label("");
            }
            for k in 0..len {
                let day = first + k;
                let mut text = RichText::new(format!("{:>2}", k + 1)).monospace();
                if day == today {
                    text = text.strong().underline();
                }
                if ui.add(Button::selectable(chosen == Some(day), text).min_size(egui::vec2(26.0, 20.0))).clicked() {
                    picked = Some(day);
                }
                if (lead + k + 1) % 7 == 0 {
                    ui.end_row();
                }
            }
        });
        });
    });
    picked
}
