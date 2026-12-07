//! Bibliothèque de chaînes YouTube (2.10.0) : on enregistre des chaînes, la régie lit leur flux public
//! (`/feeds/videos.xml`, sans compte ni clé) et affiche leurs vidéos dans une liste, à lancer d'un clic.
//!
//! - Le flux ne donne que les 15 dernières vidéos : à chaque actualisation, les nouvelles sont ajoutées
//!   à celles déjà connues (jusqu'à `MAX_VIDEOS_PER_CHANNEL`), la liste s'allonge donc avec le temps.
//! - Les favoris (⭐) gardent une vidéo même quand elle sort de la liste de sa chaîne.
//! - Tout est rangé dans `youtube_chaines.json`, sur ce PC.
//! - Les requêtes réseau tournent en arrière-plan ; leurs résultats arrivent par `inbox`.

use eframe::egui::{self, Color32, RichText};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::app_path;

pub const CHANNELS_FILE: &str = "youtube_chaines.json";
const MAX_VIDEOS_PER_CHANNEL: usize = 60;
const FAVORITES: &str = "__favoris";

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct YtVideo {
    pub id: String,
    pub title: String,
    /// Date de publication ISO 8601 (« 2026-12-07T02:00:22+00:00 »)
    #[serde(default)]
    pub published: String,
    #[serde(default)]
    pub channel: String,
}

impl YtVideo {
    fn thumb_url(&self) -> String {
        format!("https://i.ytimg.com/vi/{}/mqdefault.jpg", self.id)
    }

    fn date_fr(&self) -> String {
        let d = self.published.get(..10).unwrap_or("");
        let p: Vec<&str> = d.split('-').collect();
        if p.len() == 3 {
            format!("{}/{}/{}", p[2], p[1], p[0])
        } else {
            String::new()
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct YtChannel {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub videos: Vec<YtVideo>,
    /// Dernière actualisation réussie (epoch s)
    #[serde(default)]
    pub refreshed: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct YtLibrary {
    pub channels: Vec<YtChannel>,
    pub favorites: Vec<YtVideo>,
    /// Chaîne affichée (id), ou les favoris
    pub selected: String,
}

impl YtLibrary {
    fn load() -> Self {
        std::fs::read_to_string(app_path(CHANNELS_FILE))
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(app_path(CHANNELS_FILE), json);
        }
    }
}

// ───────────────────────────── Réseau ─────────────────────────────

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(15))
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
        .build()
}

fn take_channel_id(s: &str, marker: &str) -> Option<String> {
    let i = s.find(marker)? + marker.len();
    let id: String = s[i..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    (id.starts_with("UC") && id.len() == 24).then_some(id)
}

/// Trouve l'identifiant (UC…) d'une chaîne à partir de ce que la personne a collé :
/// @pseudo, pseudo seul, adresse de la chaîne ou identifiant
fn resolve_channel_id(input: &str) -> Result<String, String> {
    let s = input.trim().trim_end_matches('/');
    if s.is_empty() {
        return Err("Indique le @pseudo ou l'adresse de la chaîne.".into());
    }
    if let Some(id) = take_channel_id(s, "channel/") {
        return Ok(id);
    }
    if s.starts_with("UC") && s.len() == 24 {
        return Ok(s.to_string());
    }
    let url = if s.starts_with("http") {
        s.to_string()
    } else if s.contains("youtube.com") {
        format!("https://{s}")
    } else {
        format!("https://www.youtube.com/@{}", s.trim_start_matches('@'))
    };
    // SOCS=CAI : réponse « tout refuser » au bandeau de cookies de YouTube (sinon la page de consentement s'affiche)
    let body = agent()
        .get(&url)
        .set("Cookie", "SOCS=CAI")
        .set("Accept-Language", "fr-FR,fr;q=0.9")
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(404, _) => "Chaîne introuvable : vérifie le @pseudo.".to_string(),
            other => format!("YouTube ne répond pas ({other})."),
        })?
        .into_string()
        .map_err(|e| e.to_string())?;
    take_channel_id(&body, "\"externalId\":\"")
        .or_else(|| take_channel_id(&body, "youtube.com/channel/"))
        .ok_or_else(|| "Chaîne introuvable : vérifie le @pseudo ou l'adresse.".to_string())
}

/// Lit le flux public d'une chaîne : son nom et ses dernières vidéos
fn fetch_feed(channel_id: &str) -> Result<(String, Vec<YtVideo>), String> {
    let url = format!("https://www.youtube.com/feeds/videos.xml?channel_id={channel_id}");
    let xml = agent()
        .get(&url)
        .call()
        .map_err(|e| format!("Flux de la chaîne indisponible ({e})."))?
        .into_string()
        .map_err(|e| e.to_string())?;
    let doc = roxmltree::Document::parse(&xml).map_err(|e| format!("Flux illisible ({e})."))?;
    let feed = doc.root_element();
    let child_text = |n: roxmltree::Node, name: &str| -> String {
        n.children()
            .find(|c| c.is_element() && c.tag_name().name() == name)
            .and_then(|c| c.text())
            .unwrap_or("")
            .trim()
            .to_string()
    };
    let name = child_text(feed, "title");
    let videos = feed
        .children()
        .filter(|n| n.is_element() && n.tag_name().name() == "entry")
        .map(|e| YtVideo {
            id: child_text(e, "videoId"),
            title: child_text(e, "title"),
            published: child_text(e, "published"),
            channel: name.clone(),
        })
        .filter(|v| !v.id.is_empty())
        .collect();
    Ok((name, videos))
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// ───────────────────────────── État et actions ─────────────────────────────

enum Msg {
    Feed { id: String, name: String, videos: Vec<YtVideo>, added: bool },
    Error(String),
}

/// Ce que la personne a demandé dans la liste
pub enum YtAction {
    /// Lancer sur le live
    Play(String, String),
    /// Préparer sans afficher
    Load(String, String),
    /// Pause / reprise de la vidéo à l'antenne
    TogglePause,
}

pub struct YtChannels {
    lib: YtLibrary,
    inbox: Arc<Mutex<Vec<Msg>>>,
    busy: Arc<AtomicUsize>,
    input: String,
    search: String,
    status: String,
    confirm_remove: Option<String>,
}

impl YtChannels {
    pub fn new() -> Self {
        let s = Self {
            lib: YtLibrary::load(),
            inbox: Arc::new(Mutex::new(Vec::new())),
            busy: Arc::new(AtomicUsize::new(0)),
            input: String::new(),
            search: String::new(),
            status: String::new(),
            confirm_remove: None,
        };
        // À l'ouverture de la régie : actualise les chaînes qui ne l'ont pas été depuis 30 min
        let stale: Vec<String> = s
            .lib
            .channels
            .iter()
            .filter(|c| now_secs().saturating_sub(c.refreshed) > 1800)
            .map(|c| c.id.clone())
            .collect();
        for id in stale {
            s.spawn_refresh(id);
        }
        s
    }

    fn spawn_refresh(&self, id: String) {
        let inbox = self.inbox.clone();
        let busy = self.busy.clone();
        busy.fetch_add(1, Ordering::SeqCst);
        thread::spawn(move || {
            let msg = match fetch_feed(&id) {
                Ok((name, videos)) => Msg::Feed { id, name, videos, added: false },
                Err(e) => Msg::Error(e),
            };
            if let Ok(mut q) = inbox.lock() {
                q.push(msg);
            }
            busy.fetch_sub(1, Ordering::SeqCst);
        });
    }

    fn spawn_add(&self, input: String) {
        let inbox = self.inbox.clone();
        let busy = self.busy.clone();
        busy.fetch_add(1, Ordering::SeqCst);
        thread::spawn(move || {
            let msg = match resolve_channel_id(&input).and_then(|id| fetch_feed(&id).map(|(n, v)| (id, n, v))) {
                Ok((id, name, videos)) => Msg::Feed { id, name, videos, added: true },
                Err(e) => Msg::Error(e),
            };
            if let Ok(mut q) = inbox.lock() {
                q.push(msg);
            }
            busy.fetch_sub(1, Ordering::SeqCst);
        });
    }

    /// Intègre les résultats arrivés en arrière-plan
    fn process_inbox(&mut self) {
        let msgs: Vec<Msg> = self.inbox.lock().map(|mut q| q.drain(..).collect()).unwrap_or_default();
        if msgs.is_empty() {
            return;
        }
        for m in msgs {
            match m {
                Msg::Error(e) => self.status = format!("⚠️ {e}"),
                Msg::Feed { id, name, videos, added } => {
                    let ch = match self.lib.channels.iter_mut().position(|c| c.id == id) {
                        Some(i) => &mut self.lib.channels[i],
                        None => {
                            self.lib.channels.push(YtChannel { id: id.clone(), ..Default::default() });
                            self.lib.channels.last_mut().unwrap()
                        }
                    };
                    if !name.is_empty() {
                        ch.name = name.clone();
                    }
                    // Les nouvelles vidéos s'ajoutent aux anciennes : la liste grandit au fil des actualisations
                    for v in videos.into_iter().rev() {
                        if let Some(old) = ch.videos.iter_mut().find(|o| o.id == v.id) {
                            *old = v;
                        } else {
                            ch.videos.push(v);
                        }
                    }
                    ch.videos.sort_by(|a, b| b.published.cmp(&a.published));
                    ch.videos.truncate(MAX_VIDEOS_PER_CHANNEL);
                    ch.refreshed = now_secs();
                    if added {
                        self.lib.selected = id.clone();
                        self.input.clear();
                        self.status = format!("✅ Chaîne ajoutée : {}", ch.name);
                    }
                }
            }
        }
        self.lib.save();
    }

    fn is_favorite(&self, id: &str) -> bool {
        self.lib.favorites.iter().any(|f| f.id == id)
    }

    fn toggle_favorite(&mut self, v: &YtVideo) {
        if let Some(i) = self.lib.favorites.iter().position(|f| f.id == v.id) {
            self.lib.favorites.remove(i);
        } else {
            self.lib.favorites.insert(0, v.clone());
        }
        self.lib.save();
    }

    /// Bloc « 📺 Mes chaînes YouTube ». `current_id` : vidéo YouTube chargée sur la scène.
    pub fn render(&mut self, ui: &mut egui::Ui, current_id: &str, video_on_live: bool, paused: bool) -> Option<YtAction> {
        self.process_inbox();
        let busy = self.busy.load(Ordering::SeqCst) > 0;
        if busy {
            ui.ctx().request_repaint_after(Duration::from_millis(300));
        }
        let mut action: Option<YtAction> = None;

        egui::Frame::group(ui.style())
            .fill(Color32::from_rgb(28, 18, 24))
            .stroke(egui::Stroke::new(1.2_f32,Color32::from_rgb(239, 68, 68)))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("📺 MES CHAÎNES YOUTUBE").strong().size(13.0).color(Color32::from_rgb(252, 165, 165)));
                ui.add_space(4.0);

                // Ajout d'une chaîne
                ui.horizontal_wrapped(|ui| {
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut self.input)
                            .hint_text("@pseudo ou adresse de la chaîne")
                            .desired_width(260.0),
                    );
                    let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if (ui.add_enabled(!busy, egui::Button::new("➕ Ajouter la chaîne")).clicked() || enter)
                        && !self.input.trim().is_empty()
                        && !busy
                    {
                        self.status = "⏳ Recherche de la chaîne…".into();
                        self.spawn_add(self.input.clone());
                    }
                    if ui
                        .add_enabled(!busy && !self.lib.channels.is_empty(), egui::Button::new("🔄 Actualiser"))
                        .on_hover_text("Récupère les nouvelles vidéos de toutes les chaînes")
                        .clicked()
                    {
                        self.status = "⏳ Actualisation…".into();
                        for c in &self.lib.channels {
                            self.spawn_refresh(c.id.clone());
                        }
                    }
                    if busy {
                        ui.spinner();
                    }
                });
                if busy && self.status.is_empty() {
                    self.status = "⏳ Actualisation…".into();
                }
                if !busy && self.status.starts_with('⏳') {
                    self.status = "✅ Listes à jour".into();
                }
                if !self.status.is_empty() {
                    ui.label(RichText::new(&self.status).size(11.0).color(Color32::from_rgb(209, 213, 219)));
                }

                if self.lib.channels.is_empty() && self.lib.favorites.is_empty() {
                    ui.label(
                        RichText::new("Ajoute une chaîne (par exemple @nomdelachaine) : ses vidéos s'afficheront ici, à lancer d'un clic.")
                            .size(11.0)
                            .color(Color32::GRAY),
                    );
                    return;
                }

                // Choix de la chaîne
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let fav_label = format!("⭐ Favoris ({})", self.lib.favorites.len());
                    if ui.selectable_label(self.lib.selected == FAVORITES, fav_label).clicked() {
                        self.lib.selected = FAVORITES.into();
                        self.lib.save();
                    }
                    for c in &self.lib.channels {
                        let label = format!("{} ({})", if c.name.is_empty() { &c.id } else { &c.name }, c.videos.len());
                        if ui.selectable_label(self.lib.selected == c.id, label).clicked() {
                            self.lib.selected = c.id.clone();
                        }
                    }
                });
                if self.lib.selected.is_empty() {
                    self.lib.selected = self.lib.channels.first().map(|c| c.id.clone()).unwrap_or_else(|| FAVORITES.into());
                }

                // Recherche
                ui.horizontal_wrapped(|ui| {
                    ui.label("🔍");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .hint_text("Rechercher un titre dans toutes les chaînes")
                            .desired_width(280.0),
                    );
                    if !self.search.is_empty() && ui.small_button("✖").clicked() {
                        self.search.clear();
                    }
                });

                // Vidéos à afficher
                let query = self.search.trim().to_lowercase();
                let videos: Vec<YtVideo> = if !query.is_empty() {
                    let mut all: Vec<YtVideo> = self.lib.channels.iter().flat_map(|c| c.videos.iter().cloned()).collect();
                    for f in &self.lib.favorites {
                        if !all.iter().any(|v| v.id == f.id) {
                            all.push(f.clone());
                        }
                    }
                    all.retain(|v| v.title.to_lowercase().contains(&query) || v.channel.to_lowercase().contains(&query));
                    all.sort_by(|a, b| b.published.cmp(&a.published));
                    all
                } else if self.lib.selected == FAVORITES {
                    self.lib.favorites.clone()
                } else {
                    self.lib
                        .channels
                        .iter()
                        .find(|c| c.id == self.lib.selected)
                        .map(|c| c.videos.clone())
                        .unwrap_or_default()
                };

                // Retrait de la chaîne affichée (avec confirmation)
                if query.is_empty() && self.lib.selected != FAVORITES {
                    let sel = self.lib.selected.clone();
                    ui.horizontal_wrapped(|ui| {
                        if self.confirm_remove.as_deref() == Some(sel.as_str()) {
                            ui.label(RichText::new("Retirer cette chaîne de la liste ?").size(11.0).color(Color32::from_rgb(251, 146, 60)));
                            if ui.small_button("Oui, retirer").clicked() {
                                self.lib.channels.retain(|c| c.id != sel);
                                self.lib.selected.clear();
                                self.confirm_remove = None;
                                self.lib.save();
                            }
                            if ui.small_button("Annuler").clicked() {
                                self.confirm_remove = None;
                            }
                        } else if ui.small_button("🗑️ Retirer cette chaîne").clicked() {
                            self.confirm_remove = Some(sel.clone());
                        }
                    });
                }

                ui.add_space(4.0);
                if videos.is_empty() {
                    let msg = if !query.is_empty() {
                        "Aucune vidéo ne correspond à ta recherche."
                    } else if self.lib.selected == FAVORITES {
                        "Pas encore de favoris : clique ☆ à côté d'une vidéo pour la garder ici."
                    } else {
                        "Aucune vidéo pour l'instant (clique 🔄 Actualiser)."
                    };
                    ui.label(RichText::new(msg).size(11.0).color(Color32::GRAY));
                    return;
                }

                let mut fav_toggle: Option<YtVideo> = None;
                egui::ScrollArea::vertical()
                    .id_salt("yt_channel_videos")
                    .max_height(380.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for v in &videos {
                            let playing = v.id == current_id;
                            let fill = if playing { Color32::from_rgb(52, 24, 30) } else { Color32::from_rgb(34, 24, 30) };
                            egui::Frame::none().fill(fill).rounding(6.0).inner_margin(5.0).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::Image::new(v.thumb_url())
                                            .fit_to_exact_size(egui::vec2(128.0, 72.0))
                                            .rounding(4.0),
                                    );
                                    ui.vertical(|ui| {
                                        ui.add(egui::Label::new(RichText::new(&v.title).strong().size(12.0).color(Color32::WHITE)).wrap());
                                        let mut meta = format!("{} · {}", v.channel, v.date_fr());
                                        if playing {
                                            meta.push_str(match (video_on_live, paused) {
                                                (true, true) => "  ·  ⏸ en pause sur le live",
                                                (true, false) => "  ·  🔴 sur le live",
                                                _ => "  ·  📋 chargée",
                                            });
                                        }
                                        ui.label(RichText::new(meta).size(10.5).color(Color32::from_rgb(156, 163, 175)));
                                        ui.horizontal_wrapped(|ui| {
                                            if playing && video_on_live {
                                                // Vidéo à l'antenne : pause / reprise
                                                let (t, c) = if paused {
                                                    ("▶ Reprendre", Color32::from_rgb(22, 163, 74))
                                                } else {
                                                    ("⏸ Pause", Color32::from_rgb(202, 138, 4))
                                                };
                                                let b = egui::Button::new(RichText::new(t).strong().color(Color32::WHITE)).fill(c);
                                                if ui.add(b).clicked() {
                                                    action = Some(YtAction::TogglePause);
                                                }
                                            } else {
                                                let play = egui::Button::new(RichText::new("▶ Sur le live").strong().color(Color32::WHITE))
                                                    .fill(Color32::from_rgb(185, 28, 28));
                                                if ui.add(play).clicked() {
                                                    action = Some(YtAction::Play(v.id.clone(), v.title.clone()));
                                                }
                                            }
                                            if ui.button("📋 Charger").on_hover_text("Prépare la vidéo sans l'afficher").clicked() {
                                                action = Some(YtAction::Load(v.id.clone(), v.title.clone()));
                                            }
                                            let star = if self.is_favorite(&v.id) { "⭐" } else { "☆" };
                                            if ui.button(star).on_hover_text("Favori").clicked() {
                                                fav_toggle = Some(v.clone());
                                            }
                                        });
                                    });
                                });
                            });
                            ui.add_space(3.0);
                        }
                    });
                if let Some(v) = fav_toggle {
                    self.toggle_favorite(&v);
                }
            });
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Test réseau manuel : `cargo test --release yt_resolve -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn yt_resolve() {
        for input in ["@YouTube", "YouTube", "https://www.youtube.com/@YouTube"] {
            let id = resolve_channel_id(input).expect("résolution");
            println!("{input} -> {id}");
            assert_eq!(id, "UCBR8-60-B28hp2BmDPdntcQ");
        }
        let (name, videos) = fetch_feed("UCBR8-60-B28hp2BmDPdntcQ").expect("flux");
        println!("{name} : {} vidéos, 1re = {:?} ({})", videos.len(), videos[0].title, videos[0].date_fr());
        assert!(!videos.is_empty());
    }
}
