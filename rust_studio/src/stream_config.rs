//! Onglet « 📡 Stream » : configuration de TikTok LIVE Studio et du multistream.
//!
//! Les réglages (dont les clés de stream) sont rangés à part, dans `stream_config.json`
//! (ignoré par Git). Ils ne passent jamais par `live_state.json` ni par `/state`,
//! que les pages de scène lisent.

use eframe::egui::{self, Color32, RichText};
use serde::{Deserialize, Serialize};
use std::os::windows::process::CommandExt;
use std::process::Command;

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
    Autre,
}

impl Platform {
    const ALL: [Platform; 5] = [Platform::Kick, Platform::Facebook, Platform::YouTube, Platform::Twitch, Platform::Autre];

    fn label(self) -> &'static str {
        match self {
            Platform::Kick => "🟩 Kick",
            Platform::Facebook => "🟦 Facebook",
            Platform::YouTube => "🟥 YouTube",
            Platform::Twitch => "🟪 Twitch",
            Platform::Autre => "⬜ Autre",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Platform::Kick => "Kick",
            Platform::Facebook => "Facebook",
            Platform::YouTube => "YouTube",
            Platform::Twitch => "Twitch",
            Platform::Autre => "Autre",
        }
    }

    /// Adresse de serveur connue (vide quand chaque compte a la sienne, comme sur Kick)
    fn default_server(self) -> &'static str {
        match self {
            Platform::Facebook => "rtmps://live-api-s.facebook.com:443/rtmp/",
            Platform::YouTube => "rtmp://a.rtmp.youtube.com/live2",
            Platform::Twitch => "rtmp://live.twitch.tv/app",
            Platform::Kick | Platform::Autre => "",
        }
    }

    fn where_to_find(self) -> &'static str {
        match self {
            Platform::Kick => "kick.com → Tableau de bord créateur → Paramètres → Stream : copie « Stream URL » et « Stream Key ».",
            Platform::Facebook => "facebook.com/live/producer → « Utiliser une clé de stream » : copie la clé.",
            Platform::YouTube => "studio.youtube.com → Passer au direct → Diffusion : copie la clé de flux.",
            Platform::Twitch => "dashboard.twitch.tv → Paramètres → Stream : copie la clé de stream principale.",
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
}

/// Le programme TikTok LIVE Studio trouvé sur ce PC
pub fn detect_tiktok_studio() -> Option<String> {
    TIKTOK_STUDIO_CANDIDATES
        .iter()
        .find(|p| std::path::Path::new(p).exists())
        .map(|p| p.to_string())
}

/// Fenêtre principale de TikTok LIVE Studio, si le logiciel est ouvert
pub fn tiktok_studio_window() -> Option<windows::Win32::Foundation::HWND> {
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
    unsafe { FindWindowW(None, w!("TikTok LIVE Studio")).ok().filter(|h| !h.is_invalid()) }
}

/// Lance TikTok LIVE Studio, ou le ramène au premier plan s'il est déjà ouvert.
/// `custom` : chemin choisi dans l'onglet Stream (vide = détection automatique).
pub fn launch_or_focus_tiktok_studio(custom: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE};
    if let Some(hwnd) = tiktok_studio_window() {
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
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

pub fn render_tab_stream(ui: &mut egui::Ui, cfg: &mut StreamConfig, tab: &mut StreamTabUi) {
    let mut changed = false;

    ui.label(RichText::new("📡 CONFIGURATION DU STREAM").strong().size(15.0).color(Color32::WHITE));
    hint(ui, "🔒 Ces réglages, dont tes clés de stream, restent sur ce PC (stream_config.json) : ils ne sont jamais envoyés sur GitHub ni affichés sur la scène.");
    ui.add_space(8.0);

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
        ui.label(
            RichText::new("ℹ️ La diffusion vers ces plateformes arrive dans une prochaine version. Ici, tu prépares tes plateformes et tes clés à l'avance.")
                .size(11.0)
                .color(Color32::from_rgb(251, 191, 36)),
        );
        ui.add_space(4.0);

        let mut remove: Option<usize> = None;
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
                        // Le serveur suit la plateforme tant qu'il n'a pas été modifié à la main
                        if d.server_url.trim().is_empty() || d.server_url == before.default_server() {
                            d.server_url = d.platform.default_server().to_string();
                        }
                        if d.name.trim().is_empty() || d.name == before.name() {
                            d.name = d.platform.name().to_string();
                        }
                        changed = true;
                    }
                    ui.label("Nom :");
                    changed |= ui.add(egui::TextEdit::singleline(&mut d.name).desired_width(140.0)).changed();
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
                    ui.label(RichText::new("✅ Prête").size(11.0).color(Color32::from_rgb(34, 197, 94)));
                } else {
                    hint(ui, &format!("Où trouver ces infos : {}", d.platform.where_to_find()));
                }
            });
            ui.add_space(4.0);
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

            ui.label("Son :");
            ui.horizontal(|ui| {
                changed |= ui.checkbox(&mut cfg.audio_mic, "🎤 Micro").changed();
                changed |= ui.checkbox(&mut cfg.audio_pc, "🔊 Son du PC").changed();
            });
            ui.end_row();
        });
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
            "FFmpeg (gratuit) enverra l'image vers les plateformes. Il n'est pas encore nécessaire : la régie proposera de l'installer quand la diffusion sera prête.",
        );
    });

    if changed {
        cfg.save();
    }
}
