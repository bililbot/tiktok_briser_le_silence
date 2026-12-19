//! 2.21.0 : outils d'automatisation du live.
//!
//! - **Annonces automatiques** : chaque annonce cochée passe à son tour, reste à l'écran `show_secs`, puis la
//!   régie attend `gap_secs` avant la suivante (`auto_annonce_tick`, appelé 5 fois par seconde).
//! - **Conducteur** : étapes préparées (branche, annonce, vidéo, chrono, jingle…) lancées d'un bouton ou avec F7.
//! - **Webcam** : réglages de l'encart webcam des scènes (la page ouvre la caméra, voir stage_subtitles.js).

use eframe::egui::{self, Color32, RichText, Rounding, Stroke};
use serde::{Deserialize, Serialize};

use crate::{
    apply_branch, current_annonce, extract_youtube_id, fire_jingle, journal_log, now_secs, put_annonce_in_box,
    save_state_json, stash_annonce_draft, FullLiveState, SavedAnnonce, TelecommandeApp,
};

const VIOLET: Color32 = Color32::from_rgb(216, 180, 254);
const GRIS: Color32 = Color32::from_rgb(156, 163, 175);
const VERT: Color32 = Color32::from_rgb(22, 163, 74);
const ROUGE: Color32 = Color32::from_rgb(185, 28, 28);

// ───────────────────────────── Annonces automatiques ─────────────────────────────

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoAnnonces {
    pub on: bool,
    /// Temps entre deux annonces (de la disparition de l'une à l'apparition de la suivante)
    pub gap_secs: u32,
    /// Temps d'affichage de chaque annonce
    pub show_secs: u32,
    #[serde(skip)]
    pub run: AutoRun,
}

impl Default for AutoAnnonces {
    fn default() -> Self {
        Self { on: false, gap_secs: 300, show_secs: 20, run: AutoRun::default() }
    }
}

/// Déroulement en cours (jamais enregistré)
#[derive(Clone, Debug, Default)]
pub struct AutoRun {
    next_ts: f64,
    hide_ts: f64,
    /// Prochaine place à essayer dans la liste
    pos: usize,
    /// Annonce affichée par l'automatisme
    shown: Option<SavedAnnonce>,
    /// Contenu du cadre avant l'annonce automatique, remis après
    prev: Option<(SavedAnnonce, Option<usize>)>,
    /// Dernière frappe dans le cadre d'annonce : pas d'annonce automatique pendant qu'on écrit
    pub edit_ts: f64,
}

/// Remet dans le cadre ce qui y était avant l'annonce automatique
fn restore_box(st: &mut FullLiveState) {
    if let Some((a, idx)) = st.auto_ann.run.prev.take() {
        put_annonce_in_box(st, &a, false);
        st.custom_box_saved_idx = idx;
    }
}

fn next_auto_index(st: &FullLiveState) -> Option<usize> {
    let n = st.saved_annonces.len();
    (0..n)
        .map(|k| (st.auto_ann.run.pos + k) % n)
        .find(|i| st.saved_annonces[*i].auto && !st.saved_annonces[*i].is_empty())
}

/// Ce qui empêche une annonce automatique de passer maintenant
fn auto_blocked(st: &FullLiveState, now: f64) -> Option<&'static str> {
    if st.shield_active {
        Some("bouclier actif")
    } else if st.video_active && st.video_solo {
        Some("vidéo seule à l'écran")
    } else if st.custom_box_visible {
        Some("une annonce est déjà affichée à la main")
    } else if now - st.auto_ann.run.edit_ts < 20.0 {
        Some("tu écris une annonce")
    } else {
        None
    }
}

/// Fait avancer les annonces automatiques. Renvoie vrai si l'état a changé (à enregistrer).
pub fn auto_annonce_tick(st: &mut FullLiveState, now: f64) -> bool {
    if !st.auto_ann.on {
        return false;
    }
    let gap = st.auto_ann.gap_secs as f64;
    if let Some(shown) = st.auto_ann.run.shown.clone() {
        let still = st.custom_box_visible && shown.same_content(&current_annonce(st));
        if !still {
            // Reprise à la main : retirée, modifiée ou remplacée
            st.auto_ann.run.shown = None;
            st.auto_ann.run.next_ts = now + gap;
            if st.custom_box_visible {
                if let Some((a, _)) = st.auto_ann.run.prev.take() {
                    if !a.is_empty() && !st.saved_annonces.iter().any(|s| s.same_all(&a)) {
                        st.custom_box_draft = Some(a);
                    }
                }
            } else {
                restore_box(st);
            }
            return true;
        }
        if now >= st.auto_ann.run.hide_ts {
            st.auto_ann.run.shown = None;
            st.auto_ann.run.next_ts = now + gap;
            st.custom_box_visible = false;
            restore_box(st);
            return true;
        }
        return false;
    }
    if st.auto_ann.run.next_ts == 0.0 {
        st.auto_ann.run.next_ts = now + gap;
    }
    if now < st.auto_ann.run.next_ts {
        return false;
    }
    if auto_blocked(st, now).is_some() {
        // On laisse un peu d'air une fois la place libre
        st.auto_ann.run.next_ts = now + gap.min(5.0);
        return false;
    }
    let Some(i) = next_auto_index(st) else { return false };
    let a = st.saved_annonces[i].clone();
    st.auto_ann.run.prev = Some((current_annonce(st), st.custom_box_saved_idx));
    put_annonce_in_box(st, &a, true);
    st.custom_box_saved_idx = Some(i);
    st.auto_ann.run.shown = Some(a);
    st.auto_ann.run.hide_ts = now + st.auto_ann.show_secs.max(3) as f64;
    st.auto_ann.run.pos = i + 1;
    true
}

/// Met en marche (première annonce tout de suite) ou arrête les annonces automatiques
pub fn set_auto_annonces(st: &mut FullLiveState, on: bool, now: f64) {
    st.auto_ann.on = on;
    if on {
        st.auto_ann.run = AutoRun { next_ts: now, ..Default::default() };
    } else {
        if st.auto_ann.run.shown.take().is_some() {
            st.custom_box_visible = false;
            restore_box(st);
        }
        st.auto_ann.run = AutoRun::default();
    }
}

/// Passe tout de suite à l'annonce suivante
fn skip_to_next(st: &mut FullLiveState, now: f64) {
    if st.auto_ann.run.shown.take().is_some() {
        st.custom_box_visible = false;
        restore_box(st);
    }
    st.auto_ann.run.edit_ts = 0.0;
    st.auto_ann.run.next_ts = now;
}

/// Au démarrage de la régie : la webcam reste éteinte, et une annonce automatique restée affichée est retirée
pub fn on_startup(st: &mut FullLiveState) {
    st.webcam.on = false;
    if st.auto_ann.on {
        let cur = current_annonce(st);
        if st.saved_annonces.iter().any(|a| a.auto && a.same_content(&cur)) {
            st.custom_box_visible = false;
        }
    }
}

fn fmt_secs(s: f64) -> String {
    let s = s.max(0.0).ceil() as u64;
    if s >= 60 {
        format!("{} min {:02} s", s / 60, s % 60)
    } else {
        format!("{s} s")
    }
}

/// Durée réglable en minutes et secondes
fn min_sec(ui: &mut egui::Ui, secs: &mut u32, min: u32, max: u32) -> bool {
    let (mut m, mut s) = (*secs / 60, *secs % 60);
    let mut c = ui.add(egui::DragValue::new(&mut m).range(0..=max / 60).suffix(" min").speed(0.1)).changed();
    c |= ui.add(egui::DragValue::new(&mut s).range(0..=59).suffix(" s").speed(0.3)).changed();
    if c {
        *secs = (m * 60 + s).clamp(min, max);
    }
    c
}

// ───────────────────────────── Conducteur ─────────────────────────────

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EtapeVideo {
    pub youtube: bool,
    /// Identifiant YouTube ou chemin du fichier
    pub source: String,
    pub titre: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Etape {
    pub nom: String,
    /// Aide-mémoire, visible seulement dans la régie
    pub note: String,
    /// Identifiant de branche ("" : ne pas changer)
    pub branche: String,
    pub annonce: Option<SavedAnnonce>,
    pub video: Option<EtapeVideo>,
    pub chrono_secs: u32,
    /// Identifiant du jingle ("" : aucun)
    pub jingle: String,
    /// Afficher les numéros d'urgence
    pub urgences: bool,
    /// Bandeau d'avertissement ; avec une vidéo, il passe avant elle pendant `avertissement_secs`
    pub avertissement: bool,
    pub avertissement_secs: u32,
    /// Afficher les numéros d'urgence quand la vidéo de l'étape se termine
    pub numeros_apres_video: bool,
    /// Retirer d'abord ce que l'étape d'avant affichait
    pub nettoyer: bool,
}

impl Default for Etape {
    fn default() -> Self {
        Self {
            nom: String::new(),
            note: String::new(),
            branche: String::new(),
            annonce: None,
            video: None,
            chrono_secs: 0,
            jingle: String::new(),
            urgences: false,
            avertissement: false,
            avertissement_secs: 8,
            numeros_apres_video: false,
            nettoyer: true,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Conducteur {
    pub nom: String,
    pub etapes: Vec<Etape>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Conducteurs {
    pub liste: Vec<Conducteur>,
    pub actif: usize,
    /// Étape en cours (None : pas commencé)
    pub pos: Option<usize>,
    /// Vidéo qui partira après l'avertissement (heure, vidéo)
    #[serde(skip)]
    attente: Option<(f64, EtapeVideo)>,
    /// Numéros d'urgence à afficher quand la vidéo se termine
    #[serde(skip)]
    numeros_apres: bool,
}

impl Conducteurs {
    fn courant(&self) -> Option<&Conducteur> {
        self.liste.get(self.actif)
    }

    fn suivante(&self) -> Option<usize> {
        let n = self.courant()?.etapes.len();
        let i = self.pos.map(|p| p + 1).unwrap_or(0);
        (i < n).then_some(i)
    }
}

fn lancer_video(st: &mut FullLiveState, v: &EtapeVideo) {
    st.yt_queue = None;
    if v.youtube {
        st.video_source_type = "youtube".into();
        st.video_youtube_id = v.source.clone();
        st.video_title = format!("🔴 {}", v.titre);
    } else {
        st.video_source_type = "local".into();
        st.video_file_path = v.source.clone();
        st.video_title = format!("🎥 {}", v.titre);
    }
    st.video_active = true;
    st.video_cmd_id += 1;
    st.video_cmd_action = "play".into();
    st.branch_timestamp = now_secs();
}

/// Lance l'étape n°`i` du conducteur choisi
pub fn jouer_etape(st: &mut FullLiveState, i: usize, now: f64) -> bool {
    let Some(e) = st.conducteurs.courant().and_then(|c| c.etapes.get(i)).cloned() else { return false };
    st.conducteurs.pos = Some(i);
    st.conducteurs.attente = None;
    st.conducteurs.numeros_apres = false;
    if e.nettoyer {
        st.custom_box_visible = false;
        st.video_active = false;
        st.yt_queue = None;
        st.article.visible = false;
        st.timer_active = false;
        st.timer_running = false;
        st.emergency_visible = false;
        st.trigger_warning_visible = false;
    }
    if !e.branche.is_empty() {
        apply_branch(st, &e.branche);
    }
    if e.urgences {
        st.emergency_visible = true;
    }
    if e.avertissement {
        st.trigger_warning_visible = true;
    }
    if let Some(a) = &e.annonce {
        stash_annonce_draft(st);
        put_annonce_in_box(st, a, true);
        st.custom_box_saved_idx = st.saved_annonces.iter().position(|s| s.same_all(a));
    }
    if let Some(v) = &e.video {
        st.conducteurs.numeros_apres = e.numeros_apres_video;
        if e.avertissement {
            st.conducteurs.attente = Some((now + e.avertissement_secs as f64, v.clone()));
        } else {
            lancer_video(st, v);
        }
    }
    if e.chrono_secs > 0 {
        st.timer_active = true;
        st.timer_running = true;
        st.timer_total_secs = e.chrono_secs;
        st.timer_end_ts = now + e.chrono_secs as f64;
        st.timer_remaining_secs = e.chrono_secs as f64;
        st.timer_gong_done = false;
    }
    if !e.jingle.is_empty() {
        fire_jingle(st, &e.jingle);
    }
    st.branch_timestamp = now;
    journal_log(st, format!("🎬 Conducteur, étape {} : {}", i + 1, e.nom));
    true
}

/// Étape suivante du conducteur (bouton et F7)
pub fn etape_suivante(st: &mut FullLiveState) -> bool {
    match st.conducteurs.suivante() {
        Some(i) => jouer_etape(st, i, now_secs()),
        None => false,
    }
}

/// Vidéo après l'avertissement, puis numéros d'urgence à la fin de la vidéo
pub fn conducteur_tick(st: &mut FullLiveState, now: f64) -> bool {
    if let Some((quand, v)) = st.conducteurs.attente.clone() {
        if now < quand {
            return false;
        }
        st.conducteurs.attente = None;
        st.trigger_warning_visible = false;
        lancer_video(st, &v);
        return true;
    }
    if st.conducteurs.numeros_apres && !st.video_active {
        st.conducteurs.numeros_apres = false;
        st.emergency_visible = true;
        return true;
    }
    false
}

// ───────────────────────────── Webcam ─────────────────────────────

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct WebcamConfig {
    pub on: bool,
    /// Nom de la caméra ("" : celle par défaut)
    pub device: String,
    /// "rect" (16:9), "vertical" (9:16), "carre" ou "rond"
    pub shape: String,
    pub mirror: bool,
    pub border: u32,
    pub border_color: String,
    /// Place demandée par la régie, en % de la scène ; appliquée par les scènes quand `place_id` change
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub full: bool,
    pub place_id: u64,
}

impl Default for WebcamConfig {
    fn default() -> Self {
        Self {
            on: false,
            device: String::new(),
            shape: "rect".into(),
            mirror: true,
            border: 3,
            border_color: "#c084fc".into(),
            left: 5.0,
            top: 8.0,
            width: 40.0,
            full: false,
            place_id: 0,
        }
    }
}

/// Ce que la scène dit de la caméra (jamais enregistré)
#[derive(Clone, Debug, Default)]
pub struct WebcamInfo {
    pub devices: Vec<String>,
    pub status: String,
}

/// Message d'une scène sur la caméra : liste des caméras et état (`/webcam_status`)
pub fn webcam_message(st: &mut FullLiveState, val: &serde_json::Value) {
    if let Some(list) = val.get("devices").and_then(|v| v.as_array()) {
        st.webcam_info.devices =
            list.iter().filter_map(|v| v.as_str()).filter(|s| !s.is_empty()).take(20).map(|s| s.chars().take(120).collect()).collect();
    }
    if let Some(code) = val.get("status").and_then(|v| v.as_str()) {
        st.webcam_info.status = match code {
            "ok" => "🟢 Caméra en marche".into(),
            "off" => String::new(),
            "NotAllowedError" => "❌ La scène n'a pas le droit d'utiliser la caméra : clique « Autoriser » dans la fenêtre de la scène (icône de caméra dans la barre du haut), puis éteins et rallume la webcam.".into(),
            "NotReadableError" | "AbortError" => "❌ Caméra déjà utilisée par un autre programme (TikTok LIVE Studio ?) : libère-la, la régie réessaie toutes les 5 s.".into(),
            "NotFoundError" | "OverconstrainedError" => "❌ Caméra introuvable : vérifie qu'elle est branchée.".into(),
            "demande" => "⏳ Regarde la fenêtre de la scène : elle demande l'autorisation d'utiliser la caméra.".into(),
            _ => "❌ La caméra n'a pas pu démarrer.".into(),
        };
    }
}

/// La place de la webcam a changé sur la scène (souris) : les curseurs de la régie suivent
pub fn webcam_layout_seen(st: &mut FullLiveState, format: &str, layout: &serde_json::Value) {
    if format != st.preferred_stage_format {
        return;
    }
    let Some(w) = layout.get("webcamWidget") else { return };
    let get = |k: &str| w.get(k).and_then(|v| v.as_f64()).map(|v| v as f32);
    if let (Some(l), Some(t), Some(wi)) = (get("leftPct"), get("topPct"), get("widthPct")) {
        st.webcam.left = l;
        st.webcam.top = t;
        st.webcam.width = wi;
    }
}

// ───────────────────────────── Interface ─────────────────────────────

fn cadre(ui: &mut egui::Ui, col: Color32, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::none()
        .fill(Color32::from_rgb(20, 24, 34))
        .stroke(Stroke::new(1.2_f32, col))
        .rounding(Rounding::same(8.0))
        .inner_margin(egui::Margin::same(10.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

fn bouton(ui: &mut egui::Ui, txt: &str, col: Color32) -> bool {
    ui.add(egui::Button::new(RichText::new(txt).strong().color(Color32::WHITE)).fill(col)).clicked()
}

fn note(ui: &mut egui::Ui, txt: &str) {
    ui.label(RichText::new(txt).size(11.0).color(GRIS));
}

impl TelecommandeApp {
    /// 🔁 Annonces automatiques : marche / arrêt, minuteurs, annonces qui tournent
    pub(crate) fn section_annonces_auto(&mut self, ui: &mut egui::Ui) {
        let Ok(mut st) = self.state.lock() else { return };
        let now = now_secs();
        let mut changed = false;
        cadre(ui, Color32::from_rgb(168, 85, 247), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("🔁 ANNONCES AUTOMATIQUES").strong().size(13.5).color(VIOLET));
                let on = st.auto_ann.on;
                if bouton(ui, if on { "⏹ ARRÊTER" } else { "▶ DÉMARRER" }, if on { ROUGE } else { VERT }) {
                    set_auto_annonces(&mut st, !on, now);
                    changed = true;
                }
                if on && ui.button("⏭ La suivante maintenant").clicked() {
                    skip_to_next(&mut st, now);
                    changed = true;
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("⏱️ Temps entre deux annonces :");
                if min_sec(ui, &mut st.auto_ann.gap_secs, 5, 7200) {
                    // Le nouveau réglage compte tout de suite, sans attendre la fin de l'ancien
                    let gap = st.auto_ann.gap_secs as f64;
                    if st.auto_ann.run.shown.is_none() && st.auto_ann.run.next_ts > 0.0 {
                        st.auto_ann.run.next_ts = now + gap;
                    }
                    changed = true;
                }
                for (l, s) in [("30 s", 30u32), ("1 min", 60), ("5 min", 300), ("10 min", 600)] {
                    if ui.small_button(l).clicked() {
                        st.auto_ann.gap_secs = s;
                        if st.auto_ann.run.shown.is_none() && st.auto_ann.run.next_ts > 0.0 {
                            st.auto_ann.run.next_ts = now + s as f64;
                        }
                        changed = true;
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("👁️ Chaque annonce reste affichée :");
                changed |= min_sec(ui, &mut st.auto_ann.show_secs, 3, 1800);
            });
            if st.auto_ann.on {
                let txt = if st.auto_ann.run.shown.is_some() {
                    format!("🔴 À l'écran : « {} », encore {}", current_annonce(&st).label(), fmt_secs(st.auto_ann.run.hide_ts - now))
                } else if let Some(i) = next_auto_index(&st) {
                    let nom = st.saved_annonces[i].label();
                    match auto_blocked(&st, now) {
                        Some(why) if st.auto_ann.run.next_ts - now < 6.0 => format!("⏸ « {nom} » attend : {why}"),
                        _ => format!("⏳ Prochaine : « {nom} » dans {}", fmt_secs(st.auto_ann.run.next_ts - now)),
                    }
                } else {
                    "⚠️ Aucune annonce cochée : coche-en au moins une ci-dessous.".to_string()
                };
                ui.label(RichText::new(txt).color(Color32::from_rgb(134, 239, 172)));
            }
            if st.saved_annonces.is_empty() {
                note(ui, "Enregistre d'abord des annonces dans 🖼️ Contenus → 📢 Annonce.");
            } else {
                note(ui, "Coche les annonces qui tournent, dans l'ordre de ta liste :");
                for a in st.saved_annonces.iter_mut() {
                    let label = a.label();
                    changed |= ui.checkbox(&mut a.auto, label).changed();
                }
                note(ui, "En pause toute seule pendant une vidéo seule à l'écran, le bouclier, ou quand tu affiches ou écris une annonce.");
            }
        });
        if changed {
            save_state_json(&st);
        }
    }

    /// 🎬 Conducteur : déroulé du live, étape par étape
    pub(crate) fn section_conducteur(&mut self, ui: &mut egui::Ui) {
        let videos: Vec<(String, String)> = self
            .library
            .files
            .iter()
            .map(|f| {
                let nom = std::path::Path::new(f).file_stem().and_then(|n| n.to_str()).unwrap_or("Vidéo").replace('_', " ");
                (f.clone(), nom)
            })
            .collect();
        let Ok(mut st) = self.state.lock() else { return };
        let mut changed = false;
        cadre(ui, Color32::from_rgb(59, 130, 246), |ui| {
            let actif = st.conducteurs.actif;
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("🎬 CONDUCTEUR DU LIVE").strong().size(13.5).color(Color32::from_rgb(147, 197, 253)));
                if !st.conducteurs.liste.is_empty() {
                    let mut choix = actif;
                    egui::ComboBox::from_id_salt("conducteur_choix")
                        .selected_text(st.conducteurs.courant().map(|c| c.nom.clone()).unwrap_or_default())
                        .show_ui(ui, |ui| {
                            for (i, c) in st.conducteurs.liste.iter().enumerate() {
                                ui.selectable_value(&mut choix, i, &c.nom);
                            }
                        });
                    if choix != actif {
                        st.conducteurs.actif = choix;
                        st.conducteurs.pos = None;
                        changed = true;
                    }
                }
                if ui.button("➕ Nouveau").on_hover_text("Un conducteur par type de live, par exemple").clicked() {
                    let n = st.conducteurs.liste.len() + 1;
                    st.conducteurs.liste.push(Conducteur {
                        nom: format!("Live {n}"),
                        etapes: vec![Etape { nom: "Ouverture".into(), ..Default::default() }],
                    });
                    st.conducteurs.actif = n - 1;
                    st.conducteurs.pos = None;
                    changed = true;
                }
            });
            let Some(c) = st.conducteurs.courant().cloned() else {
                note(ui, "Prépare les étapes de ton live (branche, annonce, vidéo, chrono, jingle), puis passe de l'une à l'autre d'un seul bouton ou avec F7.");
                return;
            };

            // Lancement
            let pos = st.conducteurs.pos;
            let suiv = st.conducteurs.suivante();
            let mut jouer: Option<usize> = None;
            ui.horizontal_wrapped(|ui| {
                let txt = match suiv {
                    Some(i) => format!("⏭ {} : {}  (F7)", if pos.is_none() { "COMMENCER" } else { "ÉTAPE SUIVANTE" }, c.etapes[i].nom),
                    None => "✅ Dernière étape atteinte".to_string(),
                };
                let b = egui::Button::new(RichText::new(txt).strong().size(14.0).color(Color32::WHITE))
                    .fill(VERT)
                    .min_size(egui::vec2(220.0, 34.0));
                if ui.add_enabled(suiv.is_some(), b).clicked() {
                    jouer = suiv;
                }
                if let Some(p) = pos {
                    if p > 0 && ui.button("⏮ Précédente").clicked() {
                        jouer = Some(p - 1);
                    }
                    if ui.button("↺ Au début").on_hover_text("Repart de la première étape, sans rien changer à l'écran").clicked() {
                        st.conducteurs.pos = None;
                        changed = true;
                    }
                }
            });
            for (i, e) in c.etapes.iter().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("▶").on_hover_text("Lancer cette étape").clicked() {
                        jouer = Some(i);
                    }
                    let en_cours = pos == Some(i);
                    let mut t = RichText::new(format!("{}{}. {}", if en_cours { "🔴 " } else { "" }, i + 1, e.nom));
                    if en_cours {
                        t = t.strong().color(Color32::from_rgb(134, 239, 172));
                    }
                    ui.label(t);
                    let mut quoi = String::new();
                    for (oui, s) in [
                        (!e.branche.is_empty(), "🎛️"),
                        (e.annonce.is_some(), "📢"),
                        (e.video.is_some(), "🎬"),
                        (e.chrono_secs > 0, "⏱️"),
                        (!e.jingle.is_empty(), "🔊"),
                        (e.avertissement, "⚠️"),
                        (e.urgences || e.numeros_apres_video, "📞"),
                    ] {
                        if oui {
                            quoi.push_str(s);
                        }
                    }
                    ui.label(quoi);
                    if !e.note.trim().is_empty() {
                        note(ui, &format!("📝 {}", e.note));
                    }
                });
            }
            if let Some((quand, _)) = &st.conducteurs.attente {
                ui.label(RichText::new(format!("⚠️ Avertissement : la vidéo part dans {}", fmt_secs(quand - now_secs()))).color(Color32::from_rgb(252, 165, 165)));
            }
            if let Some(i) = jouer {
                changed |= jouer_etape(&mut st, i, now_secs());
            }

            // Préparation
            egui::CollapsingHeader::new("✏️ Préparer les étapes").id_salt("conducteur_edit").show(ui, |ui| {
                let mut c = c.clone();
                let mut supprimer = false;
                ui.horizontal_wrapped(|ui| {
                    ui.label("Nom du conducteur :");
                    ui.add(egui::TextEdit::singleline(&mut c.nom).desired_width(160.0));
                    ui.menu_button("🗑️ Supprimer", |ui| {
                        if ui.button("Oui, supprimer ce conducteur").clicked() {
                            supprimer = true;
                            ui.close_menu();
                        }
                    });
                });
                let n = c.etapes.len();
                let (mut monter, mut enlever, mut copier) = (None, None, None);
                for (i, e) in c.etapes.iter_mut().enumerate() {
                    egui::CollapsingHeader::new(format!("{}. {}", i + 1, e.nom)).id_salt(("etape", i)).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if ui.add_enabled(i > 0, egui::Button::new("⬆")).clicked() {
                                monter = Some(i);
                            }
                            if ui.add_enabled(i + 1 < n, egui::Button::new("⬇")).clicked() {
                                monter = Some(i + 1);
                            }
                            if ui.button("⧉ Copier").clicked() {
                                copier = Some(i);
                            }
                            if ui.button("🗑️ Enlever").clicked() {
                                enlever = Some(i);
                            }
                        });
                        etape_editor(ui, i, e, &st, &videos);
                    });
                }
                if let Some(i) = monter {
                    c.etapes.swap(i - 1, i);
                }
                if let Some(i) = copier {
                    let e = c.etapes[i].clone();
                    c.etapes.insert(i + 1, e);
                }
                if let Some(i) = enlever {
                    c.etapes.remove(i);
                }
                if bouton(ui, "➕ Ajouter une étape", Color32::from_rgb(37, 99, 235)) {
                    let n = c.etapes.len() + 1;
                    c.etapes.push(Etape { nom: format!("Étape {n}"), ..Default::default() });
                }
                let actif = st.conducteurs.actif;
                if supprimer {
                    st.conducteurs.liste.remove(actif);
                    st.conducteurs.actif = 0;
                    st.conducteurs.pos = None;
                    changed = true;
                } else if st.conducteurs.liste[actif] != c {
                    // L'étape en cours garde sa place autant que possible
                    st.conducteurs.pos = st.conducteurs.pos.filter(|p| *p < c.etapes.len());
                    st.conducteurs.liste[actif] = c;
                    changed = true;
                }
            });
        });
        if changed {
            save_state_json(&st);
        }
    }

    /// 📷 Webcam sur les scènes
    pub(crate) fn section_webcam(&mut self, ui: &mut egui::Ui) {
        let Ok(mut st) = self.state.lock() else { return };
        let info = st.webcam_info.clone();
        let mut w = st.webcam.clone();
        let (mut changed, mut place) = (false, false);
        cadre(ui, Color32::from_rgb(20, 184, 166), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("📷 WEBCAM SUR LA SCÈNE").strong().size(13.5).color(Color32::from_rgb(94, 234, 212)));
                if bouton(ui, if w.on { "⏹ ÉTEINDRE" } else { "▶ ALLUMER" }, if w.on { ROUGE } else { VERT }) {
                    w.on = !w.on;
                    changed = true;
                }
            });
            if w.on && !info.status.is_empty() {
                ui.label(RichText::new(&info.status).size(11.5));
            }
            note(ui, "Pour faire un live sans TikTok LIVE Studio. Une caméra ne sert souvent qu'à un seul programme à la fois. Elle reste éteinte au démarrage de la régie.");
            if !info.devices.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Caméra :");
                    egui::ComboBox::from_id_salt("webcam_device")
                        .selected_text(if w.device.is_empty() { "Par défaut" } else { &w.device })
                        .show_ui(ui, |ui| {
                            changed |= ui.selectable_value(&mut w.device, String::new(), "Par défaut").changed();
                            for d in &info.devices {
                                changed |= ui.selectable_value(&mut w.device, d.clone(), d).changed();
                            }
                        });
                });
            }
            ui.horizontal_wrapped(|ui| {
                ui.label("Forme :");
                for (k, l) in [("rect", "▭ 16:9"), ("vertical", "▯ 9:16"), ("carre", "◻ Carré"), ("rond", "◯ Rond")] {
                    if ui.selectable_label(w.shape == k, l).clicked() {
                        w.shape = k.into();
                        w.full = false;
                        place = true;
                    }
                }
                changed |= ui.checkbox(&mut w.mirror, "Miroir").changed();
                ui.label("Bord :");
                changed |= ui.add(egui::DragValue::new(&mut w.border).range(0..=20).suffix(" px")).changed();
                let mut col = crate::hex_color(&w.border_color);
                if ui.color_edit_button_srgba(&mut col).changed() {
                    w.border_color = format!("#{:02x}{:02x}{:02x}", col.r(), col.g(), col.b());
                    changed = true;
                }
            });
            egui::Grid::new("webcam_place").num_columns(2).show(ui, |ui| {
                for (l, v, r) in [
                    ("↔ Position", &mut w.left, 0.0..=95.0),
                    ("↕ Hauteur", &mut w.top, 0.0..=95.0),
                    ("🔍 Taille", &mut w.width, 8.0..=100.0),
                ] {
                    ui.label(l);
                    if ui.add(egui::Slider::new(v, r).suffix(" %").fixed_decimals(0)).changed() {
                        w.full = false;
                        place = true;
                    }
                    ui.end_row();
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("Placer :");
                for (l, x, y, wi, full) in [
                    ("↖ Haut gauche", 3.0, 6.0, 30.0, false),
                    ("↗ Haut droite", 67.0, 6.0, 30.0, false),
                    ("⏺ Centre", 25.0, 25.0, 50.0, false),
                    ("⛶ Toute la scène", 0.0, 0.0, 100.0, true),
                ] {
                    if ui.small_button(l).clicked() {
                        (w.left, w.top, w.width, w.full) = (x, y, wi, full);
                        place = true;
                    }
                }
            });
            note(ui, "Tu peux aussi la déplacer et l'agrandir à la souris, directement sur la scène. Les autres encarts passent devant elle.");
        });
        if place {
            w.place_id += 1;
        }
        if changed || place {
            st.webcam = w;
            save_state_json(&st);
        }
    }
}

fn etape_editor(ui: &mut egui::Ui, i: usize, e: &mut Etape, st: &FullLiveState, videos: &[(String, String)]) {
    egui::Grid::new(("etape_grid", i)).num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
        ui.label("Nom :");
        ui.add(egui::TextEdit::singleline(&mut e.nom).desired_width(240.0));
        ui.end_row();

        ui.label("Aide-mémoire :");
        ui.add(egui::TextEdit::singleline(&mut e.note).hint_text("visible seulement par toi").desired_width(240.0));
        ui.end_row();

        ui.label("🎛️ Branche :");
        let nom = st.branches.iter().find(|b| b.id == e.branche).map(|b| b.label.clone()).unwrap_or_else(|| "Ne pas changer".into());
        egui::ComboBox::from_id_salt(("etape_branche", i)).selected_text(nom).show_ui(ui, |ui| {
            ui.selectable_value(&mut e.branche, String::new(), "Ne pas changer");
            for b in &st.branches {
                ui.selectable_value(&mut e.branche, b.id.clone(), &b.label);
            }
        });
        ui.end_row();

        ui.label("📢 Annonce :");
        egui::ComboBox::from_id_salt(("etape_annonce", i))
            .selected_text(e.annonce.as_ref().map(|a| a.label()).unwrap_or_else(|| "Aucune".into()))
            .show_ui(ui, |ui| {
                if ui.selectable_label(e.annonce.is_none(), "Aucune").clicked() {
                    e.annonce = None;
                }
                for a in &st.saved_annonces {
                    let choisie = e.annonce.as_ref().is_some_and(|x| x.same_all(a));
                    if ui.selectable_label(choisie, a.label()).clicked() {
                        e.annonce = Some(a.clone());
                    }
                }
            });
        ui.end_row();

        ui.label("🎬 Vidéo :");
        ui.vertical(|ui| {
            egui::ComboBox::from_id_salt(("etape_video", i))
                .width(240.0)
                .selected_text(e.video.as_ref().map(|v| v.titre.clone()).unwrap_or_else(|| "Aucune".into()))
                .show_ui(ui, |ui| {
                    if ui.selectable_label(e.video.is_none(), "Aucune").clicked() {
                        e.video = None;
                    }
                    for (f, nom) in videos {
                        let choisie = e.video.as_ref().is_some_and(|v| v.source == *f);
                        if ui.selectable_label(choisie, nom).clicked() {
                            e.video = Some(EtapeVideo { youtube: false, source: f.clone(), titre: nom.clone() });
                        }
                    }
                });
            let id = ui.id().with(("etape_yt", i));
            let mut url = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_default();
            if ui.add(egui::TextEdit::singleline(&mut url).hint_text("ou colle un lien YouTube").desired_width(240.0)).changed() {
                let vid = extract_youtube_id(&url);
                if vid.len() == 11 {
                    e.video = Some(EtapeVideo { youtube: true, source: vid.clone(), titre: format!("YouTube {vid}") });
                    url.clear();
                }
                ui.data_mut(|d| d.insert_temp(id, url));
            }
        });
        ui.end_row();

        ui.label("⏱️ Chrono :");
        ui.horizontal(|ui| {
            min_sec(ui, &mut e.chrono_secs, 0, 7200);
            note(ui, if e.chrono_secs == 0 { "(pas de chrono)" } else { "" });
        });
        ui.end_row();

        ui.label("🔊 Jingle :");
        let nom = match e.jingle.as_str() {
            "" => "Aucun".to_string(),
            "sirene" => "🚨 Sirène".into(),
            "airhorn" => "📢 Airhorn".into(),
            id => st.custom_jingles.iter().find(|j| j.id == id).map(|j| j.label.clone()).unwrap_or_else(|| "Jingle supprimé".into()),
        };
        egui::ComboBox::from_id_salt(("etape_jingle", i)).selected_text(nom).show_ui(ui, |ui| {
            ui.selectable_value(&mut e.jingle, String::new(), "Aucun");
            for j in &st.custom_jingles {
                ui.selectable_value(&mut e.jingle, j.id.clone(), &j.label);
            }
            ui.selectable_value(&mut e.jingle, "sirene".into(), "🚨 Sirène");
            ui.selectable_value(&mut e.jingle, "airhorn".into(), "📢 Airhorn");
        });
        ui.end_row();
    });
    ui.checkbox(&mut e.urgences, "📞 Afficher les numéros d'urgence");
    ui.checkbox(&mut e.avertissement, "⚠️ Afficher l'avertissement « sujet sensible »");
    if e.video.is_some() {
        if e.avertissement {
            ui.horizontal(|ui| {
                ui.label("      la vidéo part après");
                ui.add(egui::DragValue::new(&mut e.avertissement_secs).range(3..=60).suffix(" s"));
            });
        }
        ui.checkbox(&mut e.numeros_apres_video, "📞 Numéros d'urgence quand la vidéo se termine");
    }
    ui.checkbox(&mut e.nettoyer, "🧹 Retirer d'abord ce que l'étape d'avant affichait");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ann(t: &str, auto: bool) -> SavedAnnonce {
        SavedAnnonce { text: t.into(), auto, ..Default::default() }
    }

    fn etat() -> FullLiveState {
        let mut st = FullLiveState::default();
        st.saved_annonces = vec![ann("A", true), ann("B", false), ann("C", true)];
        st.custom_box_visible = false;
        st.custom_box_has_title = false;
        st.custom_box_text = "brouillon".into();
        st.auto_ann.gap_secs = 60;
        st.auto_ann.show_secs = 10;
        st
    }

    #[test]
    fn annonces_tournent_avec_le_minuteur() {
        let mut st = etat();
        set_auto_annonces(&mut st, true, 1000.0);
        assert!(auto_annonce_tick(&mut st, 1000.0));
        assert!(st.custom_box_visible && st.custom_box_text == "A");
        assert!(!auto_annonce_tick(&mut st, 1009.0));
        // 10 s plus tard : retirée, et le brouillon revient dans le cadre
        assert!(auto_annonce_tick(&mut st, 1010.0));
        assert!(!st.custom_box_visible && st.custom_box_text == "brouillon");
        // 60 s entre deux annonces ; B n'est pas cochée
        assert!(!auto_annonce_tick(&mut st, 1069.0));
        assert!(auto_annonce_tick(&mut st, 1070.0));
        assert_eq!(st.custom_box_text, "C");
        auto_annonce_tick(&mut st, 1080.0);
        auto_annonce_tick(&mut st, 1140.0);
        assert_eq!(st.custom_box_text, "A");
        // Arrêt : l'annonce automatique est retirée
        set_auto_annonces(&mut st, false, 1141.0);
        assert!(!st.custom_box_visible && st.custom_box_text == "brouillon");
    }

    #[test]
    fn annonces_attendent_la_video_et_la_main() {
        let mut st = etat();
        st.video_active = true;
        st.video_solo = true;
        set_auto_annonces(&mut st, true, 1000.0);
        auto_annonce_tick(&mut st, 1000.0);
        assert!(!st.custom_box_visible);
        st.video_active = false;
        auto_annonce_tick(&mut st, 1003.0);
        assert!(!st.custom_box_visible);
        auto_annonce_tick(&mut st, 1005.0);
        assert!(st.custom_box_visible);
        // Retirée à la main : on repart pour un tour complet
        st.custom_box_visible = false;
        auto_annonce_tick(&mut st, 1006.0);
        assert_eq!(st.custom_box_text, "brouillon");
        assert!(!auto_annonce_tick(&mut st, 1065.0));
        assert!(auto_annonce_tick(&mut st, 1066.0));
    }

    #[test]
    fn conducteur_enchaine_les_etapes() {
        let mut st = etat();
        st.emergency_visible = false;
        st.conducteurs.liste = vec![Conducteur {
            nom: "Test".into(),
            etapes: vec![
                Etape { nom: "Intro".into(), annonce: Some(ann("A", true)), chrono_secs: 60, jingle: "gong".into(), ..Default::default() },
                Etape {
                    nom: "Témoignage".into(),
                    video: Some(EtapeVideo { youtube: true, source: "abcdefghijk".into(), titre: "v".into() }),
                    avertissement: true,
                    numeros_apres_video: true,
                    ..Default::default()
                },
            ],
        }];
        let jingles = st.jingle_cmd_id;
        assert!(etape_suivante(&mut st));
        assert!(st.custom_box_visible && st.timer_running && st.jingle_key == "gong" && st.jingle_cmd_id == jingles + 1);
        // Étape 2 : l'avertissement d'abord, la vidéo après 8 s
        assert!(jouer_etape(&mut st, 1, 2000.0));
        assert!(!st.custom_box_visible && !st.timer_active && st.trigger_warning_visible && !st.video_active);
        assert!(!conducteur_tick(&mut st, 2007.0));
        assert!(conducteur_tick(&mut st, 2008.0));
        assert!(st.video_active && !st.trigger_warning_visible && st.video_youtube_id == "abcdefghijk");
        // Fin de la vidéo : numéros d'urgence
        assert!(!conducteur_tick(&mut st, 2009.0));
        st.video_active = false;
        assert!(conducteur_tick(&mut st, 2100.0) && st.emergency_visible);
        // Plus d'étape : rien ne bouge
        assert!(!etape_suivante(&mut st));
    }

    #[test]
    fn anciens_reglages_lisibles() {
        let a: SavedAnnonce = serde_json::from_str(r#"{"text":"x"}"#).unwrap();
        assert!(a.auto);
        let w: WebcamConfig = serde_json::from_str("{}").unwrap();
        assert!(!w.on && w.shape == "rect");
    }
}
