//! Onglet « 📡 Stream » : configuration de TikTok LIVE Studio et du multistream.
//!
//! Les réglages (dont les clés de stream) sont rangés à part, dans `stream_config.json`
//! (ignoré par Git). Ils ne passent jamais par `live_state.json` ni par `/state`,
//! que les pages de scène lisent.

use eframe::egui::{self, Color32, RichText};
use serde::{Deserialize, Serialize};
use std::os::windows::process::CommandExt;
use std::process::Command;

use crate::stream_engine::{capture_preview, detect_ffmpeg, effective_bitrates, live_destinations, mix_settings, EngineStatus, StreamEngine, PREVIEW_FILE};
use crate::audio_mix::{active_apps, SoundSource, DUCKING, MIC_LEVEL, REGIE_KEY};
use crate::ext_chat::{ChatPlatform, ExtChatConfig, ExtChats};
use crate::{app_path, CREATE_NO_WINDOW};

pub const STREAM_CONFIG_FILE: &str = "stream_config.json";

const TIKTOK_STUDIO_CANDIDATES: [&str; 2] = [
    r"C:\Program Files\TikTok LIVE Studio\TikTok LIVE Studio Launcher.exe",
    r"C:\Program Files (x86)\TikTok LIVE Studio\TikTok LIVE Studio Launcher.exe",
];
const TIKTOK_STUDIO_SHORTCUT: &str = r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\TikTok LIVE Studio.lnk";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Platform {
    Kick,
    Facebook,
    YouTube,
    Twitch,
    /// 2.21.0 : seulement pour les comptes à qui TikTok donne une clé de stream
    TikTok,
    Autre,
}

impl Platform {
    const ALL: [Platform; 6] =
        [Platform::Kick, Platform::Facebook, Platform::YouTube, Platform::Twitch, Platform::TikTok, Platform::Autre];

    fn label(self) -> &'static str {
        match self {
            Platform::Kick => "🟩 Kick",
            Platform::Facebook => "🟦 Facebook",
            Platform::YouTube => "🟥 YouTube",
            Platform::Twitch => "🟪 Twitch",
            Platform::TikTok => "⬛ TikTok",
            Platform::Autre => "⬜ Autre",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Platform::Kick => "Kick",
            Platform::Facebook => "Facebook",
            Platform::YouTube => "YouTube",
            Platform::Twitch => "Twitch",
            Platform::TikTok => "TikTok",
            Platform::Autre => "Autre",
        }
    }

    /// Adresse de serveur connue (vide quand chaque compte a la sienne, comme sur Kick)
    fn default_server(self) -> &'static str {
        match self {
            Platform::Facebook => "rtmps://live-api-s.facebook.com:443/rtmp/",
            Platform::YouTube => "rtmp://a.rtmp.youtube.com/live2",
            Platform::Twitch => "rtmp://live.twitch.tv/app",
            Platform::Kick | Platform::TikTok | Platform::Autre => "",
        }
    }

    /// Débit vidéo maximal accepté par la plateforme (kbit/s), d'après ses recommandations
    pub fn max_video_kbps(self) -> u32 {
        match self {
            Platform::Kick => 8000,
            Platform::Facebook => 9000,
            Platform::Twitch => 6000,
            Platform::YouTube | Platform::TikTok | Platform::Autre => 51000,
        }
    }

    /// Débit audio maximal (kbit/s)
    pub fn max_audio_kbps(self) -> u32 {
        match self {
            Platform::Facebook => 256,
            Platform::Twitch => 160,
            _ => 320,
        }
    }

    /// Recommandations de la plateforme, en bref
    fn advice(self) -> &'static str {
        match self {
            Platform::Kick => "Kick conseille : H.264 en débit constant, 1 000 à 8 000 kbit/s (6 000 suffisent en 1080p), une image clé toutes les 2 s. Le serveur (Stream URL) est propre à ton compte : copie-le aussi.",
            Platform::Facebook => "Facebook conseille : RTMPS, H.264, son AAC 48 kHz stéréo (128 kbit/s idéal, 256 au plus), une image clé toutes les 2 s, réglages inchangés pendant le direct. Un direct ne peut pas dépasser 8 heures.",
            Platform::YouTube => "YouTube conseille : H.264, une image clé toutes les 2 s ; en 1080p 30 i/s, 6 000 kbit/s ou plus.",
            Platform::Twitch => "Twitch conseille : 6 000 kbit/s au plus, une image clé toutes les 2 s.",
            Platform::TikTok => "TikTok attend une image verticale 9:16. Sans TikTok LIVE Studio, il n'y a ni invités ni effets TikTok : seulement l'image et le son envoyés par la régie. Les likes, cadeaux et le chat marchent comme d'habitude.",
            Platform::Autre => "Vérifie les réglages conseillés par la plateforme (débit, image clé).",
        }
    }

    fn where_to_find(self) -> &'static str {
        match self {
            Platform::Kick => "kick.com → Tableau de bord créateur → Paramètres → Stream : copie « Stream URL » (serveur) et « Stream Key » (clé).",
            Platform::Facebook => "facebook.com/live/producer → « Passer en direct » → « Logiciel de streaming » : copie la clé de stream (choisis une clé permanente pour ne pas la recoller à chaque direct). Le serveur est déjà rempli.",
            Platform::YouTube => "studio.youtube.com → Passer au direct → Diffusion : copie la clé de flux.",
            Platform::Twitch => "dashboard.twitch.tv → Paramètres → Stream : copie la clé de stream principale.",
            Platform::TikTok => "dans l'application TikTok : ➕ → LIVE → cherche « PC et console » (ou « PC/Mac ») : TikTok y affiche « URL du serveur » et « Clé de stream ». TikTok ne propose cette option qu'à certains comptes. La clé peut changer à chaque live : recolle-la juste avant.",
            Platform::Autre => "Copie l'adresse du serveur RTMP(S) et la clé fournies par la plateforme.",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StreamDestination {
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default = "default_platform")]
    pub platform: Platform,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub server_url: String,
    #[serde(default)]
    pub stream_key: String,
    /// 2.17.1 : nom, serveur et clé des autres plateformes déjà choisies sur cette carte, pour les retrouver
    /// en revenant dessus (jamais diffusées : seule la plateforme choisie compte)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remembered: Vec<RememberedPlatform>,
    /// 2.20.0 : son sans les sources marquées 🎵 musique (droits d'auteur)
    #[serde(default)]
    pub no_music: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RememberedPlatform {
    pub platform: Platform,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub server_url: String,
    #[serde(default)]
    pub stream_key: String,
}

impl StreamDestination {
    /// Change de plateforme en gardant de côté le nom, le serveur et la clé de l'ancienne, et en remettant
    /// ceux déjà saisis pour la nouvelle (sinon : serveur par défaut et clé vide)
    pub fn switch_platform(&mut self, from: Platform, to: Platform) {
        if from == to {
            return;
        }
        self.remembered.retain(|r| r.platform != from);
        if !self.server_url.trim().is_empty() || !self.stream_key.trim().is_empty() {
            self.remembered.push(RememberedPlatform {
                platform: from,
                name: std::mem::take(&mut self.name),
                server_url: std::mem::take(&mut self.server_url),
                stream_key: std::mem::take(&mut self.stream_key),
            });
        }
        self.platform = to;
        if let Some(i) = self.remembered.iter().position(|r| r.platform == to) {
            let r = self.remembered.remove(i);
            self.name = r.name;
            self.server_url = r.server_url;
            self.stream_key = r.stream_key;
        } else {
            self.name = to.name().to_string();
            self.server_url = to.default_server().to_string();
            self.stream_key.clear();
        }
    }
}

fn yes() -> bool {
    true
}
fn default_platform() -> Platform {
    Platform::Autre
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct StreamConfig {
    /// Chemin choisi à la main (vide = détection automatique)
    pub tiktok_studio_path: String,
    pub launch_tiktok_with_regie: bool,
    pub destinations: Vec<StreamDestination>,
    /// "tiktok_studio", "scene_16_9" ou "scene_9_16"
    pub capture_source: String,
    /// "vertical_in_16_9" ou "vertical"
    pub layout: String,
    pub resolution: String,
    pub fps: u32,
    pub video_kbps: u32,
    pub audio_kbps: u32,
    /// "amf", "nvenc", "qsv" ou "x264"
    pub encoder: String,
    pub audio_mic: bool,
    pub audio_pc: bool,
    pub ffmpeg_path: String,
    /// Recadrage de la fenêtre capturée, en pixels (pour ne garder que l'aperçu de TikTok LIVE Studio)
    pub crop_left: u32,
    pub crop_top: u32,
    pub crop_right: u32,
    pub crop_bottom: u32,
    /// 2.17.0 : trouver tout seul l'image du live dans TikTok LIVE Studio (sinon : recadrage à la main)
    pub auto_crop: bool,
    /// 2.19.0 : chats Twitch, Kick et YouTube lus dans la régie
    pub ext_chat: ExtChatConfig,
    /// 2.20.0 : programmes dont le son peut partir dans le Stream (case, volume, 🎵 musique)
    pub sound_sources: Vec<SoundSource>,
    /// Volume du micro, en %
    pub mic_volume: u32,
    /// 2.21.0 : baisser la musique (sources 🎵) quand tu parles
    pub duck_on: bool,
    pub duck_level: u32,
    pub duck_threshold: u32,
}

impl Default for StreamConfig {
    fn default() -> Self {
        Self {
            tiktok_studio_path: String::new(),
            launch_tiktok_with_regie: false,
            destinations: Vec::new(),
            capture_source: "tiktok_studio".into(),
            layout: "vertical_in_16_9".into(),
            resolution: "1920x1080".into(),
            fps: 30,
            video_kbps: 6000,
            audio_kbps: 160,
            encoder: "amf".into(),
            audio_mic: true,
            audio_pc: true,
            ffmpeg_path: String::new(),
            crop_left: 0,
            crop_top: 0,
            crop_right: 0,
            crop_bottom: 0,
            auto_crop: true,
            ext_chat: ExtChatConfig::default(),
            sound_sources: Vec::new(),
            mic_volume: 100,
            duck_on: false,
            duck_level: 25,
            duck_threshold: 6,
        }
    }
}

impl StreamConfig {
    pub fn load() -> Self {
        std::fs::read_to_string(app_path(STREAM_CONFIG_FILE))
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(app_path(STREAM_CONFIG_FILE), json);
        }
    }
}

/// État d'affichage de l'onglet (non enregistré)
#[derive(Default)]
pub struct StreamTabUi {
    pub shown_key: Option<usize>,
    pub start_error: String,
    pub preview_seen: u32,
    pub detected_ffmpeg: Option<Option<String>>,
    pub show_yt_key: bool,
}

fn fmt_duration(d: std::time::Duration) -> String {
    let s = d.as_secs();
    format!("{:02}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
}

/// Bloc « Diffusion » : démarrer / arrêter, état, statistiques, aperçu de la capture
fn render_broadcast(ui: &mut egui::Ui, cfg: &mut StreamConfig, tab: &mut StreamTabUi, engine: &mut StreamEngine) -> bool {
    let mut changed = false;
    let dests = live_destinations(cfg);
    let running = engine.is_running();
    let (status_txt, status_col) = match &engine.status {
        EngineStatus::Live => (
            format!("🔴 EN DIRECT sur {} — {}", engine.destinations_label, engine.elapsed().map(fmt_duration).unwrap_or_default()),
            Color32::from_rgb(248, 113, 113),
        ),
        EngineStatus::Starting => ("⏳ Connexion aux plateformes…".to_string(), Color32::from_rgb(251, 191, 36)),
        EngineStatus::Failed(e) => (format!("❌ Diffusion arrêtée : {e}"), Color32::from_rgb(248, 113, 113)),
        EngineStatus::Idle => ("⚪ Hors ligne".to_string(), Color32::from_rgb(156, 163, 175)),
    };
    ui.label(RichText::new(status_txt).strong().size(13.0).color(status_col));

    // Choix des plateformes : une ou plusieurs à la fois (2.18.0)
    if !cfg.destinations.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Diffuser sur :").strong());
            for d in cfg.destinations.iter_mut() {
                let ready = !d.server_url.trim().is_empty() && !d.stream_key.trim().is_empty();
                let text = if ready { d.name.clone() } else { format!("{} (à compléter)", d.name) };
                let r = ui.add_enabled(!running && ready, egui::Checkbox::new(&mut d.enabled, text));
                let r = if ready {
                    r.on_hover_text("Coche les plateformes où envoyer le direct : une seule ou plusieurs en même temps.")
                } else {
                    r.on_disabled_hover_text("Remplis d'abord son serveur et sa clé dans « Plateformes », plus bas.")
                };
                changed |= r.changed();
            }
        });
    }
    let (_, _, capped) = effective_bitrates(cfg);
    if let Some(why) = capped {
        hint(ui, &format!("📉 Débit ajusté pour respecter toutes les plateformes cochées : {why}."));
    }

    ui.horizontal_wrapped(|ui| {
        if running {
            let b = egui::Button::new(RichText::new("⏹ ARRÊTER LA DIFFUSION").strong().color(Color32::WHITE))
                .fill(Color32::from_rgb(127, 29, 29));
            if ui.add_sized([220.0, 32.0], b).clicked() {
                engine.stop();
            }
        } else {
            let label = if dests.is_empty() {
                "▶ DIFFUSER".to_string()
            } else {
                format!("▶ DIFFUSER SUR {}", dests.iter().map(|d| d.0.to_uppercase()).collect::<Vec<_>>().join(" + "))
            };
            let b = egui::Button::new(RichText::new(label).strong().color(Color32::WHITE)).fill(Color32::from_rgb(185, 28, 28));
            if ui.add_enabled(!dests.is_empty(), egui::Button::from(b)).on_disabled_hover_text("Coche au moins une plateforme prête (serveur et clé remplis)").clicked() {
                tab.start_error = match engine.start(cfg) {
                    Ok(()) => String::new(),
                    Err(e) => e,
                };
            }
        }
        if ui.add_enabled(!running, egui::Button::new("📸 Aperçu de la capture")).clicked() {
            capture_preview(cfg, engine.shared.clone());
        }
    });
    if dests.is_empty() {
        hint(ui, "Pour diffuser : ajoute une plateforme dans « Plateformes » plus bas (YouTube, Kick, Facebook…), colle son serveur et sa clé, puis coche-la ici.");
    }
    if !tab.start_error.is_empty() {
        ui.label(RichText::new(format!("⚠️ {}", tab.start_error)).size(11.5).color(Color32::from_rgb(251, 146, 60)));
    }

    let (stats, log_tail, preview_status, preview_version) = engine
        .shared
        .lock()
        .map(|sh| {
            (
                sh.stats.clone(),
                sh.log.iter().rev().take(3).cloned().collect::<Vec<_>>(),
                sh.preview_status.clone(),
                sh.preview_version,
            )
        })
        .unwrap_or_default();
    if running && !stats.is_empty() {
        hint(ui, &format!("📊 {stats}"));
    }
    if running && engine.window_restored_count > 0 {
        ui.label(
            RichText::new("ℹ️ La fenêtre capturée a été réduite : la régie l'a réaffichée (une fenêtre réduite ne donne plus d'image). Cache-la plutôt derrière une autre.")
                .size(11.0)
                .color(Color32::from_rgb(251, 191, 36)),
        );
    }
    if !log_tail.is_empty() && (running || matches!(engine.status, EngineStatus::Failed(_))) {
        ui.collapsing("Messages de FFmpeg", |ui| {
            for l in log_tail.iter().rev() {
                hint(ui, l);
            }
        });
    }

    if !preview_status.is_empty() {
        hint(ui, &preview_status);
    }
    let preview = app_path(PREVIEW_FILE);
    if preview_version > 0 && preview.is_file() {
        let uri = format!("file://{}", preview.to_string_lossy().replace('\\', "/"));
        if tab.preview_seen != preview_version {
            ui.ctx().forget_image(&uri);
            tab.preview_seen = preview_version;
        }
        ui.add(egui::Image::new(uri).max_width(ui.available_width().min(520.0)).max_height(300.0).maintain_aspect_ratio(true));
        hint(ui, "Image capturée, avant mise en page. Utilise le recadrage (bloc « Image et son ») pour ne garder que l'aperçu du live.");
    }
    changed
}

/// Le programme TikTok LIVE Studio trouvé sur ce PC
pub fn detect_tiktok_studio() -> Option<String> {
    TIKTOK_STUDIO_CANDIDATES
        .iter()
        .find(|p| std::path::Path::new(p).exists())
        .map(|p| p.to_string())
}

/// Fenêtre principale de TikTok LIVE Studio, si le logiciel est ouvert
/// TikTok LIVE Studio crée aussi des fenêtres invisibles du même nom : on ne garde que la fenêtre visible
pub fn tiktok_studio_window() -> Option<windows::Win32::Foundation::HWND> {
    crate::stream_engine::find_visible_window("TikTok LIVE Studio")
}

/// Lance TikTok LIVE Studio, ou le ramène au premier plan s'il est déjà ouvert.
/// `custom` : chemin choisi dans l'onglet Stream (vide = détection automatique).
pub fn launch_or_focus_tiktok_studio(custom: &str) {
    use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
    if let Some(hwnd) = tiktok_studio_window() {
        crate::stream_engine::unminimize(hwnd);
        unsafe {
            let _ = SetForegroundWindow(hwnd);
        }
        return;
    }
    let custom = custom.trim().trim_matches('"');
    if !custom.is_empty() && std::path::Path::new(custom).exists() {
        let _ = Command::new(custom).spawn();
        return;
    }
    if let Some(found) = detect_tiktok_studio() {
        let _ = Command::new(found).spawn();
        return;
    }
    let _ = Command::new("cmd")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["/C", "start", "", TIKTOK_STUDIO_SHORTCUT])
        .spawn();
}

/// 2.19.0 : chats Twitch, Kick et YouTube affichés dans le chat de la régie
fn render_ext_chats(ui: &mut egui::Ui, c: &mut ExtChatConfig, tab: &mut StreamTabUi, ext: &ExtChats) -> bool {
    let mut changed = false;
    hint(ui, "Les messages des plateformes cochées arrivent dans le chat de la régie, avec une pastille (🟪 Twitch, 🟥 YouTube). Ils passent par les mêmes outils que TikTok : demandes d'aide, filtre anti-insultes, questions, épinglage. Lecture seule : tu réponds sur chaque plateforme. Kick n'est pas encore possible : il n'offre pas d'accès officiel à son chat utilisable depuis ce PC.");
    ui.add_space(4.0);
    let status = |ui: &mut egui::Ui, p: ChatPlatform| {
        if let Some(s) = ext.status(p) {
            let col = if s.starts_with('🟢') {
                Color32::from_rgb(34, 197, 94)
            } else if s.starts_with('❌') {
                Color32::from_rgb(248, 113, 113)
            } else {
                Color32::from_rgb(251, 191, 36)
            };
            ui.label(RichText::new(s).size(11.0).color(col));
        }
    };
    egui::Grid::new("ext_chats_grid").num_columns(3).spacing([8.0, 6.0]).show(ui, |ui| {
        changed |= ui.checkbox(&mut c.twitch_on, "🟪 Twitch").changed();
        changed |= ui
            .add(egui::TextEdit::singleline(&mut c.twitch_channel).hint_text("nom de ta chaîne (twitch.tv/…)").desired_width(260.0))
            .changed();
        status(ui, ChatPlatform::Twitch);
        ui.end_row();


        changed |= ui.checkbox(&mut c.youtube_on, "🟥 YouTube").changed();
        changed |= ui
            .add(egui::TextEdit::singleline(&mut c.youtube_channel).hint_text("@ta_chaîne ou adresse du direct").desired_width(260.0))
            .changed();
        status(ui, ChatPlatform::YouTube);
        ui.end_row();

        ui.label("");
        ui.horizontal(|ui| {
            ui.label("Clé d'API YouTube :");
            changed |= ui
                .add(
                    egui::TextEdit::singleline(&mut c.youtube_api_key)
                        .password(!tab.show_yt_key)
                        .hint_text("AIza…")
                        .desired_width(150.0),
                )
                .changed();
            if ui.small_button(if tab.show_yt_key { "🙈" } else { "👁" }).on_hover_text("Afficher ou cacher la clé").clicked() {
                tab.show_yt_key = !tab.show_yt_key;
            }
        });
        ui.end_row();
    });
    if c.youtube_on && c.youtube_api_key.trim().is_empty() {
        ui.label(RichText::new("⚠️ YouTube a besoin de ta clé d'API pour lire le chat.").size(11.0).color(Color32::from_rgb(251, 191, 36)));
    }
    ui.collapsing("Comment obtenir la clé d'API YouTube (gratuite, 5 min)", |ui| {
        hint(ui, "1. Va sur console.cloud.google.com et connecte-toi avec ton compte Google.");
        hint(ui, "2. En haut, crée un projet (par exemple « Live Régie »).");
        hint(ui, "3. Menu ☰ → API et services → Bibliothèque : cherche « YouTube Data API v3 », puis clique « Activer ».");
        hint(ui, "4. API et services → Identifiants → Créer des identifiants → Clé API. Copie la clé et colle-la ici.");
        hint(ui, "5. Conseillé : clique la clé → Restrictions d'API → « YouTube Data API v3 » seulement → Enregistrer.");
        hint(ui, "La clé reste sur ce PC (stream_config.json). Le quota gratuit permet environ 4 h de chat par jour : la régie lit le chat YouTube toutes les 10 s. Colle l'adresse du direct plutôt que ta chaîne pour économiser le quota (la recherche du direct en coûte beaucoup).");
    });
    changed
}
fn section(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::group(ui.style())
        .fill(Color32::from_rgb(24, 26, 34))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).strong().size(13.0).color(Color32::WHITE));
            ui.add_space(4.0);
            add(ui);
        });
    ui.add_space(8.0);
}

fn hint(ui: &mut egui::Ui, txt: &str) {
    ui.label(RichText::new(txt).size(11.0).color(Color32::from_rgb(156, 163, 175)));
}

fn combo(ui: &mut egui::Ui, id: &str, value: &mut String, options: &[(&str, &str)]) -> bool {
    let mut changed = false;
    let current = options.iter().find(|(k, _)| k == value).map(|(_, l)| *l).unwrap_or("?");
    egui::ComboBox::from_id_salt(id).selected_text(current).show_ui(ui, |ui| {
        for (k, l) in options {
            if ui.selectable_label(value == k, *l).clicked() && value != k {
                *value = k.to_string();
                changed = true;
            }
        }
    });
    changed
}

fn path_status(ui: &mut egui::Ui, path: &str, empty_msg: &str) {
    let p = path.trim().trim_matches('"');
    if p.is_empty() {
        hint(ui, empty_msg);
    } else if std::path::Path::new(p).exists() {
        ui.label(RichText::new("✅ Programme trouvé").size(11.0).color(Color32::from_rgb(34, 197, 94)));
    } else {
        ui.label(RichText::new("❌ Introuvable : vérifie le chemin").size(11.0).color(Color32::from_rgb(248, 113, 113)));
    }
}

fn pick_exe(target: &mut String) -> bool {
    if let Some(p) = rfd::FileDialog::new().add_filter("Programme", &["exe"]).pick_file() {
        *target = p.to_string_lossy().to_string();
        return true;
    }
    false
}

pub fn render_tab_stream(ui: &mut egui::Ui, cfg: &mut StreamConfig, tab: &mut StreamTabUi, engine: &mut StreamEngine, ext: &ExtChats) {
    let mut changed = false;
    let auto_crop_status = engine.shared.lock().map(|sh| sh.auto_crop_status.clone()).unwrap_or_default();

    ui.label(RichText::new("📡 STREAM").strong().size(15.0).color(Color32::WHITE));
    hint(ui, "🔒 Ces réglages, dont tes clés de stream, restent sur ce PC (stream_config.json) : ils ne sont jamais envoyés sur GitHub ni affichés sur la scène.");
    ui.add_space(8.0);

    section(ui, "🔴 DIFFUSION", |ui| changed |= render_broadcast(ui, cfg, tab, engine));
    section(ui, "🎚️ SOURCES DU SON", |ui| changed |= render_sound_sources(ui, cfg, engine.is_running()));
    section(ui, "💬 CHATS DES PLATEFORMES (lecture)", |ui| changed |= render_ext_chats(ui, &mut cfg.ext_chat, tab, ext));
    let locked = engine.is_running();
    if locked {
        hint(ui, "🔒 Réglages verrouillés pendant la diffusion : arrête-la pour les modifier.");
    }
    ui.add_enabled_ui(!locked, |ui| {

    // ── TikTok LIVE Studio ─────────────────────────────────────────────
    section(ui, "🎬 TIKTOK LIVE STUDIO", |ui| {
        let detected = detect_tiktok_studio();
        ui.horizontal_wrapped(|ui| {
            ui.label("Programme :");
            changed |= ui
                .add(
                    egui::TextEdit::singleline(&mut cfg.tiktok_studio_path)
                        .hint_text(detected.as_deref().unwrap_or("chemin du .exe"))
                        .desired_width(380.0),
                )
                .changed();
            if ui.button("📂 Parcourir").clicked() {
                changed |= pick_exe(&mut cfg.tiktok_studio_path);
            }
            if ui.add_enabled(detected.is_some(), egui::Button::new("🔍 Détecter")).clicked() {
                cfg.tiktok_studio_path = detected.clone().unwrap_or_default();
                changed = true;
            }
        });
        let empty_msg = if detected.is_some() {
            "Vide : la régie utilise le programme détecté automatiquement (grisé ci-dessus)."
        } else {
            "⚠️ TikTok LIVE Studio n'a pas été trouvé automatiquement : indique son .exe avec « Parcourir »."
        };
        path_status(ui, &cfg.tiktok_studio_path, empty_msg);
        changed |= ui
            .checkbox(&mut cfg.launch_tiktok_with_regie, "Lancer TikTok LIVE Studio en même temps que la régie")
            .changed();
        ui.horizontal_wrapped(|ui| {
            let open = tiktok_studio_window().is_some();
            let txt = if open { "🎬 Afficher TikTok LIVE Studio" } else { "🚀 Lancer TikTok LIVE Studio" };
            if ui.button(txt).clicked() {
                launch_or_focus_tiktok_studio(&cfg.tiktok_studio_path);
            }
            if open {
                ui.label(RichText::new("● ouvert").size(11.0).color(Color32::from_rgb(34, 197, 94)));
            }
        });
    });

    // ── Destinations multistream ───────────────────────────────────────
    let n_on = cfg.destinations.iter().filter(|d| d.enabled).count();
    section(ui, &format!("🌐 MULTISTREAM : PLATEFORMES ({n_on} active(s))"), |ui| {
        hint(ui, "Prépare ici chaque plateforme (serveur et clé), puis coche celles où diffuser, ici ou en haut dans « Diffusion » : une seule ou plusieurs en même temps. La même image part partout.");
        ui.add_space(4.0);

        let mut remove: Option<usize> = None;
        let mut tiktok_setup = false;
        let tiktok_ok = cfg.layout == "vertical" && cfg.capture_source == "scene_9_16";
        for (i, d) in cfg.destinations.iter_mut().enumerate() {
            egui::Frame::group(ui.style()).fill(Color32::from_rgb(32, 34, 44)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    changed |= ui.checkbox(&mut d.enabled, "").on_hover_text("Diffuser sur cette plateforme").changed();
                    let before = d.platform;
                    egui::ComboBox::from_id_salt(("stream_platform", i))
                        .selected_text(d.platform.label())
                        .show_ui(ui, |ui| {
                            for p in Platform::ALL {
                                ui.selectable_value(&mut d.platform, p, p.label());
                            }
                        });
                    if d.platform != before {
                        // Chaque plateforme garde son serveur et sa clé sur cette carte
                        let to = d.platform;
                        d.platform = before;
                        d.switch_platform(before, to);
                        tab.shown_key = None;
                        changed = true;
                    }
                    ui.label("Nom :");
                    changed |= ui.add(egui::TextEdit::singleline(&mut d.name).desired_width(140.0)).changed();
                    changed |= ui
                        .checkbox(&mut d.no_music, "🎵🚫 Sans musique")
                        .on_hover_text("Cette plateforme reçoit le son sans les programmes marqués 🎵 (Spotify…), pour éviter les blocages pour droits d'auteur. Réglage des sources : bloc « Sources du son ».")
                        .changed();
                    if ui.button("🗑️").on_hover_text("Supprimer cette plateforme").clicked() {
                        remove = Some(i);
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Serveur :");
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut d.server_url)
                                .hint_text("rtmps://…")
                                .desired_width(380.0),
                        )
                        .changed();
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Clé :");
                    let visible = tab.shown_key == Some(i);
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut d.stream_key)
                                .password(!visible)
                                .hint_text("colle ta clé de stream ici")
                                .desired_width(300.0),
                        )
                        .changed();
                    let eye = if visible { "🙈 Cacher" } else { "👁 Voir" };
                    if ui.button(eye).clicked() {
                        tab.shown_key = if visible { None } else { Some(i) };
                    }
                });
                let ready = !d.server_url.trim().is_empty() && !d.stream_key.trim().is_empty();
                if ready {
                    let txt = if d.enabled { "✅ Prête, cochée pour le direct" } else { "✅ Prête (pas cochée : ne sera pas diffusée)" };
                    ui.label(RichText::new(txt).size(11.0).color(Color32::from_rgb(34, 197, 94)));
                } else {
                    hint(ui, &format!("Où trouver ces infos : {}", d.platform.where_to_find()));
                }
                hint(ui, &format!("💡 {}", d.platform.advice()));
                if d.platform == Platform::TikTok {
                    if tiktok_ok {
                        ui.label(RichText::new("✅ Image réglée pour TikTok : scène 9:16, en vertical").size(11.0).color(Color32::from_rgb(34, 197, 94)));
                    } else if ui
                        .button(RichText::new("📱 Régler l'image pour TikTok").strong())
                        .on_hover_text("Capture la scène 9:16 de la régie, en vertical, et l'ouvre. Cette image part vers toutes les plateformes cochées.")
                        .clicked()
                    {
                        tiktok_setup = true;
                    }
                    hint(ui, "📷 Pour qu'on te voie : 🖼️ Contenus → Webcam sur la scène → Allumer.");
                }
            });
            ui.add_space(4.0);
        }
        if tiktok_setup {
            cfg.capture_source = "scene_9_16".into();
            cfg.layout = "vertical".into();
            changed = true;
            if crate::stream_engine::find_visible_window("STUDIO_LIVE_TIKTOK 9:16").is_none() {
                crate::TelecommandeApp::open_stage_9_16_window();
            }
        }
        if let Some(i) = remove {
            cfg.destinations.remove(i);
            tab.shown_key = None;
            changed = true;
        }

        ui.horizontal_wrapped(|ui| {
            ui.label("➕ Ajouter :");
            for p in Platform::ALL {
                if ui.button(p.label()).clicked() {
                    cfg.destinations.push(StreamDestination {
                        enabled: true,
                        platform: p,
                        name: p.name().to_string(),
                        server_url: p.default_server().to_string(),
                        stream_key: String::new(),
                        remembered: Vec::new(),
                        no_music: false,
                    });
                    changed = true;
                }
            }
        });
    });

    // ── Image et son ───────────────────────────────────────────────────
    section(ui, "🎞️ IMAGE ET SON ENVOYÉS", |ui| {
        egui::Grid::new("stream_av_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            ui.label("Image capturée :");
            changed |= combo(
                ui,
                "stream_source",
                &mut cfg.capture_source,
                &[
                    ("tiktok_studio", "Fenêtre TikTok LIVE Studio (recommandé)"),
                    ("scene_16_9", "Scène de la régie 16:9"),
                    ("scene_9_16", "Scène de la régie 9:16"),
                ],
            );
            ui.end_row();

            ui.label("Mise en page :");
            changed |= combo(
                ui,
                "stream_layout",
                &mut cfg.layout,
                &[("vertical_in_16_9", "Image verticale centrée dans du 16:9"), ("vertical", "Vertical 9:16 tel quel")],
            );
            ui.end_row();

            ui.label("Définition :");
            changed |= combo(
                ui,
                "stream_res",
                &mut cfg.resolution,
                &[("1920x1080", "1080p (1920×1080)"), ("1280x720", "720p (1280×720)")],
            );
            ui.end_row();

            ui.label("Images par seconde :");
            ui.horizontal(|ui| {
                changed |= ui.selectable_value(&mut cfg.fps, 30, "30").changed();
                changed |= ui.selectable_value(&mut cfg.fps, 60, "60").changed();
            });
            ui.end_row();

            ui.label("Débit vidéo :");
            changed |= ui
                .add(egui::Slider::new(&mut cfg.video_kbps, 2500..=9000).step_by(500.0).suffix(" kbit/s"))
                .changed();
            ui.end_row();

            ui.label("Débit audio :");
            ui.horizontal(|ui| {
                for k in [128u32, 160, 192] {
                    changed |= ui.selectable_value(&mut cfg.audio_kbps, k, format!("{k} kbit/s")).changed();
                }
            });
            ui.end_row();

            ui.label("Encodeur :");
            changed |= combo(
                ui,
                "stream_enc",
                &mut cfg.encoder,
                &[
                    ("amf", "Carte graphique AMD (AMF)"),
                    ("nvenc", "Carte graphique NVIDIA (NVENC)"),
                    ("qsv", "Intel (QuickSync)"),
                    ("x264", "Processeur (x264, plus lourd)"),
                ],
            );
            ui.end_row();


            ui.label("Recadrage :");
            let auto_possible = cfg.capture_source == "tiktok_studio";
            ui.vertical(|ui| {
                if auto_possible {
                    changed |= ui
                        .checkbox(&mut cfg.auto_crop, "🎯 Automatique : ne garder que l'image du live")
                        .on_hover_text("Au lancement de la diffusion et à chaque aperçu, la régie trouve l'image du live dans TikTok LIVE Studio et enlève tout le reste (menus, chat, boutons).")
                        .changed();
                    if cfg.auto_crop {
                        let st = auto_crop_status.clone();
                        if !st.is_empty() {
                            ui.label(RichText::new(st).size(11.0).color(if auto_crop_status.starts_with('🎯') {
                                Color32::from_rgb(74, 222, 128)
                            } else {
                                Color32::from_rgb(251, 146, 60)
                            }));
                        }
                        ui.label(RichText::new("Si l'image n'est pas trouvée, le recadrage à la main ci-dessous sert :").size(10.5).color(Color32::GRAY));
                    }
                }
            ui.horizontal_wrapped(|ui| {
                ui.label("à la main (pixels) :");
                for (lbl, v) in [
                    ("gauche", &mut cfg.crop_left),
                    ("haut", &mut cfg.crop_top),
                    ("droite", &mut cfg.crop_right),
                    ("bas", &mut cfg.crop_bottom),
                ] {
                    ui.label(lbl);
                    changed |= ui.add(egui::DragValue::new(v).range(0..=4000).speed(2.0)).changed();
                }
                if ui.small_button("↺").on_hover_text("Pas de recadrage").clicked() {
                    cfg.crop_left = 0;
                    cfg.crop_top = 0;
                    cfg.crop_right = 0;
                    cfg.crop_bottom = 0;
                    changed = true;
                }
            });
            });
            ui.end_row();
        });
        hint(ui, "🎤 Micro et 🔊 son du PC : ceux réglés par défaut dans Windows. Le recadrage enlève des bords de la fenêtre (par exemple les panneaux de TikTok LIVE Studio) : vérifie avec « 📸 Aperçu de la capture ».");
        ui.add_space(4.0);
        let per = (cfg.video_kbps + cfg.audio_kbps) as f32 / 1000.0;
        let total = per * n_on.max(1) as f32;
        hint(
            ui,
            &format!(
                "📶 Débit d'envoi nécessaire : ~{per:.1} Mbit/s par plateforme, soit ~{total:.1} Mbit/s pour {} plateforme(s), en plus de TikTok. Garde une marge d'au moins 30 % sur ta connexion.",
                n_on.max(1)
            ),
        );
    });

    // ── Moteur FFmpeg ──────────────────────────────────────────────────
    section(ui, "⚙️ MOTEUR DE DIFFUSION (FFmpeg)", |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label("ffmpeg.exe :");
            changed |= ui
                .add(
                    egui::TextEdit::singleline(&mut cfg.ffmpeg_path)
                        .hint_text("pas encore installé")
                        .desired_width(380.0),
                )
                .changed();
            if ui.button("📂 Parcourir").clicked() {
                changed |= pick_exe(&mut cfg.ffmpeg_path);
            }
        });
        path_status(
            ui,
            &cfg.ffmpeg_path,
            "Vide : la régie utilise le FFmpeg détecté automatiquement.",
        );
        let detected = tab.detected_ffmpeg.get_or_insert_with(detect_ffmpeg).clone();
        match detected {
            Some(p) => hint(ui, &format!("🔍 FFmpeg détecté : {p}")),
            None => {
                ui.label(
                    RichText::new("⚠️ Aucun FFmpeg capable de capturer une fenêtre (version 8 ou plus) n'a été trouvé.")
                        .size(11.0)
                        .color(Color32::from_rgb(251, 146, 60)),
                );
            }
        }
    });
    });

    if changed {
        cfg.save();
    }
    // Volumes et cases du son : appliqués en direct par le mélangeur
    if let Ok(mut m) = engine.mix.lock() {
        let s = mix_settings(cfg);
        if *m != s {
            *m = s;
        }
    }
}

/// Petit indicateur de niveau
fn level_bar(ui: &mut egui::Ui, peak: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(70.0, 8.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, 2.0, Color32::from_rgb(40, 44, 56));
    let p = peak.clamp(0.0, 1.0).sqrt();
    if p > 0.01 {
        let mut r = rect;
        r.set_width(rect.width() * p);
        let col = if p > 0.9 { Color32::from_rgb(248, 113, 113) } else { Color32::from_rgb(74, 222, 128) };
        ui.painter().rect_filled(r, 2.0, col);
    }
}

/// 2.20.0 : sources du son, programme par programme
fn render_sound_sources(ui: &mut egui::Ui, cfg: &mut StreamConfig, running: bool) -> bool {
    let mut changed = false;
    hint(ui, "Choisis ce qui part dans le Stream : chaque programme qui fait du son apparaît ici tout seul. Les volumes et les cases marchent aussi pendant la diffusion. Les programmes marqués 🎵 sont retirés du son des plateformes réglées « Sans musique » (sur leur carte).");
    ui.add_space(4.0);
    let active = active_apps();
    if !cfg.sound_sources.iter().any(|s| s.key == REGIE_KEY) {
        cfg.sound_sources.insert(0, SoundSource::new_for(REGIE_KEY));
        changed = true;
    }
    for a in &active {
        if !cfg.sound_sources.iter().any(|s| s.key == a.key) {
            cfg.sound_sources.push(SoundSource::new_for(&a.key));
            changed = true;
        }
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));

    let mut remove: Option<usize> = None;
    egui::Grid::new("sound_sources_grid").num_columns(5).spacing([10.0, 6.0]).show(ui, |ui| {
        changed |= ui.checkbox(&mut cfg.audio_mic, RichText::new("🎤 Micro").strong()).changed();
        ui.label("");
        changed |= ui.add(egui::Slider::new(&mut cfg.mic_volume, 0..=200).suffix(" %")).changed();
        ui.label("");
        ui.label("");
        ui.end_row();

        changed |= ui
            .checkbox(&mut cfg.audio_pc, RichText::new("🔊 Son des programmes").strong())
            .on_hover_text("Décoché : seul le micro part dans le Stream")
            .changed();
        ui.end_row();

        for (i, s) in cfg.sound_sources.iter_mut().enumerate() {
            let live = active.iter().find(|a| a.key == s.key);
            ui.add_enabled_ui(cfg.audio_pc, |ui| {
                changed |= ui.checkbox(&mut s.send, format!("    {}", s.label)).changed();
            });
            level_bar(ui, live.map(|a| a.peak).unwrap_or(0.0));
            ui.add_enabled_ui(cfg.audio_pc && s.send, |ui| {
                changed |= ui.add(egui::Slider::new(&mut s.volume, 0..=200).suffix(" %")).changed();
            });
            changed |= ui
                .selectable_label(s.music, if s.music { "🎵 Musique" } else { "    —    " })
                .on_hover_text("Clic : marquer ou non comme musique (retirée du son « sans musique »)")
                .clicked()
                .then(|| s.music = !s.music)
                .is_some();
            if live.is_none() && s.key != REGIE_KEY {
                if ui.small_button("🗑️").on_hover_text("Retirer de la liste (il reviendra s'il refait du son)").clicked() {
                    remove = Some(i);
                }
            } else {
                ui.label("");
            }
            ui.end_row();
        }
    });
    if let Some(i) = remove {
        cfg.sound_sources.remove(i);
        changed = true;
    }
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        changed |= ui
            .checkbox(&mut cfg.duck_on, RichText::new("🎙️ Baisser la musique quand je parle").strong())
            .on_hover_text("Dans le Stream, les programmes marqués 🎵 descendent dès que tu parles, puis remontent tout seuls")
            .changed();
        if cfg.duck_on {
            ui.label("jusqu'à");
            changed |= ui.add(egui::Slider::new(&mut cfg.duck_level, 0..=80).suffix(" %")).changed();
        }
    });
    if cfg.duck_on {
        ui.horizontal_wrapped(|ui| {
            ui.label("      Se déclenche à partir du niveau :");
            changed |= ui.add(egui::Slider::new(&mut cfg.duck_threshold, 1..=40).suffix(" %")).changed();
            if running {
                use std::sync::atomic::Ordering::Relaxed;
                let lvl = MIC_LEVEL.load(Relaxed) / 10;
                let on = DUCKING.load(Relaxed);
                ui.label(
                    RichText::new(format!("🎤 {lvl} %  {}", if on { "🔉 musique baissée" } else { "🎵 musique normale" }))
                        .color(if on { Color32::from_rgb(251, 191, 36) } else { Color32::from_rgb(74, 222, 128) }),
                );
            }
        });
        if !cfg.audio_mic {
            hint(ui, "⚠️ Le micro est décoché : la musique ne peut pas baisser.");
        }
        hint(ui, "Monte le niveau si la musique baisse sans que tu parles, baisse-le si elle ne réagit pas. Avec un casque, c'est beaucoup plus fiable : sinon le micro entend la musique.");
    }
    if running {
        hint(ui, "Un programme qui n'était pas coché au lancement est ajouté dans les 2 s quand tu le coches. Si micro et programmes étaient tous deux décochés au lancement, relance la diffusion.");
    }
    hint(ui, "🎧 Avec des haut-parleurs, ton micro capte aussi la musique de la pièce : prends un casque pour un son « sans musique » vraiment propre.");
    changed
}

#[cfg(test)]
mod plateformes_tests {
    use super::*;

    fn dest(p: Platform, key: &str) -> StreamDestination {
        StreamDestination {
            enabled: true,
            platform: p,
            name: p.name().into(),
            server_url: p.default_server().into(),
            stream_key: key.into(),
            remembered: Vec::new(),
            no_music: false,
        }
    }

    #[test]
    fn chaque_plateforme_garde_sa_cle() {
        let mut d = dest(Platform::YouTube, "cle-yt");
        d.switch_platform(Platform::YouTube, Platform::Kick);
        assert_eq!(d.platform, Platform::Kick);
        assert_eq!(d.stream_key, "");
        d.server_url = "rtmps://kick.example/app".into();
        d.stream_key = "cle-kick".into();
        d.switch_platform(Platform::Kick, Platform::YouTube);
        assert_eq!((d.stream_key.as_str(), d.server_url.as_str()), ("cle-yt", "rtmp://a.rtmp.youtube.com/live2"));
        d.switch_platform(Platform::YouTube, Platform::Kick);
        assert_eq!((d.stream_key.as_str(), d.server_url.as_str()), ("cle-kick", "rtmps://kick.example/app"));
        // Une seule mémoire par plateforme, et jamais la plateforme en cours
        assert_eq!(d.remembered.len(), 1);
        assert_eq!(d.remembered[0].platform, Platform::YouTube);
    }

    #[test]
    fn ancien_fichier_sans_memoire() {
        let raw = r#"{"destinations":[{"enabled":true,"platform":"YouTube","name":"YouTube","server_url":"rtmp://a","stream_key":"k"}]}"#;
        let cfg: StreamConfig = serde_json::from_str(raw).unwrap();
        assert!(cfg.destinations[0].remembered.is_empty());
        assert!(cfg.auto_crop);
    }
}