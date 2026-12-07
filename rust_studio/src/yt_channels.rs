//! Bibliothèque de chaînes YouTube (2.10.0) : on enregistre des chaînes, la régie lit leur flux public
//! (`/feeds/videos.xml`, sans compte ni clé) et affiche leurs vidéos dans une liste, à lancer d'un clic.
//!
//! - Le flux ne donne que les 15 dernières vidéos : à chaque actualisation, les nouvelles sont ajoutées
//!   à celles déjà connues (jusqu'à `MAX_VIDEOS_PER_CHANNEL`), la liste s'allonge donc avec le temps.
//! - Les favoris (⭐) gardent une vidéo même quand elle sort de la liste de sa chaîne.
//! - Tout est rangé dans `youtube_chaines.json`, sur ce PC.
//! - Les requêtes réseau tournent en arrière-plan ; leurs résultats arrivent par `inbox`.
//!
//! Playlists (2.14.0) : on peut voir les playlists publiques d'une chaîne enregistrée (onglet « Playlists »
//! de la chaîne), en enregistrer ou en supprimer, ou en ajouter une par son lien. Leurs vidéos sont lues
//! dans la page de la playlist (`ytInitialData`, environ 100 premières vidéos), sans compte ni clé.

use eframe::egui::{self, Color32, RichText};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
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
    /// Durée affichée par YouTube (« 7:30 »), connue pour les vidéos de playlist
    #[serde(default)]
    pub duration: String,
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

/// Playlist enregistrée (2.14.0)
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct YtPlaylist {
    pub id: String,
    pub title: String,
    /// Chaîne d'où vient la playlist (si connue)
    #[serde(default)]
    pub owner: String,
    #[serde(default)]
    pub videos: Vec<YtVideo>,
    #[serde(default)]
    pub refreshed: u64,
}

/// Playlist publique d'une chaîne, telle qu'affichée dans « 📃 Playlists de la chaîne »
#[derive(Clone, Debug, Default)]
pub struct PlaylistInfo {
    pub id: String,
    pub title: String,
    /// « 12 vidéos »
    pub count: String,
    pub thumb: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct YtLibrary {
    pub channels: Vec<YtChannel>,
    pub favorites: Vec<YtVideo>,
    /// Playlists enregistrées (2.14.0)
    pub playlists: Vec<YtPlaylist>,
    /// Ce qui est affiché : id de chaîne, `pl:<id>` pour une playlist, ou les favoris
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
            duration: String::new(),
        })
        .filter(|v| !v.id.is_empty())
        .collect();
    Ok((name, videos))
}

// ───────────────────────────── Playlists ─────────────────────────────

/// Page YouTube avec le refus des cookies (sinon la page de consentement s'affiche)
fn fetch_page(url: &str) -> Result<String, String> {
    agent()
        .get(url)
        .set("Cookie", "SOCS=CAI")
        .set("Accept-Language", "fr-FR,fr;q=0.9")
        .set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120 Safari/537.36")
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(404, _) => "Page introuvable sur YouTube.".to_string(),
            other => format!("YouTube ne répond pas ({other})."),
        })?
        .into_string()
        .map_err(|e| e.to_string())
}

/// Données de la page (`ytInitialData`), là où YouTube range listes de vidéos et de playlists
fn initial_data(html: &str) -> Result<serde_json::Value, String> {
    let start = ["var ytInitialData = ", "window[\"ytInitialData\"] = "]
        .iter()
        .find_map(|m| html.find(m).map(|i| i + m.len()))
        .ok_or("Page YouTube inattendue (données absentes).")?;
    let rest = &html[start..];
    let end = rest.find(";</script>").ok_or("Page YouTube inattendue (données coupées).")?;
    serde_json::from_str(&rest[..end]).map_err(|e| format!("Page YouTube illisible ({e})."))
}

/// Tous les objets rangés sous la clé `key`, où qu'ils soient
fn find_all<'a>(v: &'a serde_json::Value, key: &str, out: &mut Vec<&'a serde_json::Value>) {
    match v {
        serde_json::Value::Object(m) => {
            for (k, child) in m {
                if k == key {
                    out.push(child);
                }
                find_all(child, key, out);
            }
        }
        serde_json::Value::Array(a) => a.iter().for_each(|c| find_all(c, key, out)),
        _ => {}
    }
}

fn str_at(v: &serde_json::Value, path: &[&str]) -> String {
    let mut cur = v;
    for p in path {
        cur = match p.parse::<usize>() {
            Ok(i) => &cur[i],
            Err(_) => &cur[*p],
        };
    }
    cur.as_str().unwrap_or("").trim().to_string()
}

/// Premier texte de pastille sur la miniature (« 7:30 », « 12 vidéos »)
fn badge_text(v: &serde_json::Value) -> String {
    let mut badges = Vec::new();
    find_all(&v["contentImage"], "thumbnailBadgeViewModel", &mut badges);
    badges.iter().map(|b| str_at(b, &["text"])).find(|t| !t.is_empty()).unwrap_or_default().replace('\u{a0}', " ")
}

fn lockups<'a>(data: &'a serde_json::Value, content_types: &[&str]) -> Vec<&'a serde_json::Value> {
    let mut all = Vec::new();
    find_all(data, "lockupViewModel", &mut all);
    all.into_iter()
        .filter(|l| content_types.contains(&l["contentType"].as_str().unwrap_or("")))
        .collect()
}

/// Identifiant de playlist (PL…, OL…, UU…) dans un lien ou tel quel
pub fn playlist_id_from(input: &str) -> Option<String> {
    let s = input.trim();
    let raw = match s.find("list=") {
        Some(i) => &s[i + 5..],
        None => s,
    };
    let id: String = raw.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    (id.len() >= 12 && ["PL", "OL", "UU", "FL"].iter().any(|p| id.starts_with(p))).then_some(id)
}

/// Playlists publiques d'une chaîne (onglet « Playlists »)
fn fetch_channel_playlists(channel_id: &str) -> Result<Vec<PlaylistInfo>, String> {
    let html = fetch_page(&format!("https://www.youtube.com/channel/{channel_id}/playlists"))?;
    let data = initial_data(&html)?;
    let mut out: Vec<PlaylistInfo> = Vec::new();
    for l in lockups(&data, &["LOCKUP_CONTENT_TYPE_PLAYLIST", "LOCKUP_CONTENT_TYPE_PODCAST"]) {
        let id = str_at(l, &["contentId"]);
        if id.is_empty() || out.iter().any(|p| p.id == id) {
            continue;
        }
        out.push(PlaylistInfo {
            title: str_at(l, &["metadata", "lockupMetadataViewModel", "title", "content"]),
            count: badge_text(l),
            thumb: str_at(
                l,
                &["contentImage", "collectionThumbnailViewModel", "primaryThumbnail", "thumbnailViewModel", "image", "sources", "0", "url"],
            ),
            id,
        });
    }
    Ok(out)
}

fn html_unescape(s: &str) -> String {
    s.replace("&#39;", "'").replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&")
}

/// Titre et vidéos d'une playlist (les ~100 premières, ce que donne la page sans compte)
fn fetch_playlist(id: &str) -> Result<(String, Vec<YtVideo>), String> {
    if id.starts_with("RD") || id == "WL" || id == "LL" {
        return Err("Cette playlist (Mix automatique, « À regarder plus tard » ou « J'aime ») ne peut pas être lue sans ton compte.".into());
    }
    let html = fetch_page(&format!("https://www.youtube.com/playlist?list={id}"))?;
    let data = initial_data(&html)?;
    let mut headers = Vec::new();
    find_all(&data, "pageHeaderViewModel", &mut headers);
    let mut title = headers
        .first()
        .map(|h| str_at(h, &["title", "dynamicTextViewModel", "text", "content"]))
        .unwrap_or_default();
    if title.is_empty() {
        if let Some(i) = html.find("<meta property=\"og:title\" content=\"") {
            let rest = &html[i + 35..];
            title = html_unescape(&rest[..rest.find('"').unwrap_or(0)]);
        }
    }
    let mut videos: Vec<YtVideo> = Vec::new();
    for l in lockups(&data, &["LOCKUP_CONTENT_TYPE_VIDEO"]) {
        let vid = str_at(l, &["contentId"]);
        if vid.len() != 11 || videos.iter().any(|v| v.id == vid) {
            continue;
        }
        videos.push(YtVideo {
            title: str_at(l, &["metadata", "lockupMetadataViewModel", "title", "content"]),
            channel: str_at(
                l,
                &["metadata", "lockupMetadataViewModel", "metadata", "contentMetadataViewModel", "metadataRows", "0", "metadataParts", "0", "text", "content"],
            ),
            duration: badge_text(l),
            published: String::new(),
            id: vid,
        });
    }
    if videos.is_empty() {
        let private = html.contains("\"PRIVATE\"") || html.contains("Cette playlist est privée") || html.contains("This playlist is private");
        return Err(if private {
            "Playlist privée : passe-la en « Non répertoriée » sur YouTube pour que la régie puisse la lire.".into()
        } else {
            "Playlist vide ou introuvable : vérifie le lien.".into()
        });
    }
    if title.is_empty() {
        title = format!("Playlist {id}");
    }
    Ok((title, videos))
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// ───────────────────────────── État et actions ─────────────────────────────

const PREVIEW: &str = "__apercu";

#[derive(Clone, Copy, PartialEq)]
enum PlMode {
    /// Enregistrer la playlist
    Add,
    /// Actualiser une playlist déjà enregistrée
    Refresh,
    /// La regarder sans l'enregistrer
    Preview,
}

enum Msg {
    Feed { id: String, name: String, videos: Vec<YtVideo>, added: bool },
    ChannelPlaylists { channel_id: String, result: Result<Vec<PlaylistInfo>, String> },
    Playlist { id: String, title: String, owner: String, videos: Vec<YtVideo>, mode: PlMode },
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
    /// Lire une playlist sur le live à partir de la vidéo n°`start`, puis enchaîner les suivantes
    PlayPlaylist { id: String, title: String, videos: Vec<(String, String)>, start: usize },
}

/// Opérations sur les playlists demandées pendant l'affichage, appliquées ensuite
enum Op {
    Save { id: String, owner: String },
    Delete(String),
    Preview { id: String, owner: String },
    Select(String),
    AskDelete(String),
    CancelDelete,
    ReloadChannel(String),
    RefreshPlaylist(String),
    ClosePreview,
}

pub struct YtChannels {
    lib: YtLibrary,
    inbox: Arc<Mutex<Vec<Msg>>>,
    busy: Arc<AtomicUsize>,
    input: String,
    search: String,
    status: String,
    confirm_remove: Option<String>,
    /// Playlists des chaînes déjà consultées (id de chaîne → liste, ou message d'erreur)
    channel_playlists: HashMap<String, Result<Vec<PlaylistInfo>, String>>,
    /// Chaînes dont on attend la liste des playlists
    loading_playlists: HashSet<String>,
    /// Chaîne dont le volet « 📃 Playlists de la chaîne » est ouvert
    show_playlists_of: Option<String>,
    /// Playlist regardée sans être enregistrée
    preview: Option<YtPlaylist>,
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
            channel_playlists: HashMap::new(),
            loading_playlists: HashSet::new(),
            show_playlists_of: None,
            preview: None,
        };
        // À l'ouverture de la régie : actualise les chaînes et playlists qui ne l'ont pas été depuis 30 min
        let stale = |t: u64| now_secs().saturating_sub(t) > 1800;
        let channels: Vec<String> = s.lib.channels.iter().filter(|c| stale(c.refreshed)).map(|c| c.id.clone()).collect();
        let playlists: Vec<(String, String)> =
            s.lib.playlists.iter().filter(|p| stale(p.refreshed)).map(|p| (p.id.clone(), p.owner.clone())).collect();
        for id in channels {
            s.spawn_refresh(id);
        }
        for (id, owner) in playlists {
            s.spawn_playlist(id, owner, PlMode::Refresh);
        }
        s
    }

    /// Lance une requête en arrière-plan ; son résultat arrive dans `inbox`
    fn spawn<F: FnOnce() -> Msg + Send + 'static>(&self, job: F) {
        let inbox = self.inbox.clone();
        let busy = self.busy.clone();
        busy.fetch_add(1, Ordering::SeqCst);
        thread::spawn(move || {
            let msg = job();
            if let Ok(mut q) = inbox.lock() {
                q.push(msg);
            }
            busy.fetch_sub(1, Ordering::SeqCst);
        });
    }

    fn spawn_refresh(&self, id: String) {
        self.spawn(move || match fetch_feed(&id) {
            Ok((name, videos)) => Msg::Feed { id, name, videos, added: false },
            Err(e) => Msg::Error(e),
        });
    }

    fn spawn_add(&self, input: String) {
        self.spawn(move || match resolve_channel_id(&input).and_then(|id| fetch_feed(&id).map(|(n, v)| (id, n, v))) {
            Ok((id, name, videos)) => Msg::Feed { id, name, videos, added: true },
            Err(e) => Msg::Error(e),
        });
    }

    fn spawn_channel_playlists(&mut self, channel_id: String) {
        if !self.loading_playlists.insert(channel_id.clone()) {
            return;
        }
        self.spawn(move || {
            let result = fetch_channel_playlists(&channel_id);
            Msg::ChannelPlaylists { channel_id, result }
        });
    }

    fn spawn_playlist(&self, id: String, owner: String, mode: PlMode) {
        self.spawn(move || match fetch_playlist(&id) {
            Ok((title, videos)) => Msg::Playlist { id, title, owner, videos, mode },
            Err(e) => Msg::Error(e),
        });
    }

    fn channel_name(&self, id: &str) -> String {
        self.lib.channels.iter().find(|c| c.id == id).map(|c| c.name.clone()).unwrap_or_default()
    }

    fn is_saved_playlist(&self, id: &str) -> bool {
        self.lib.playlists.iter().any(|p| p.id == id)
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
                Msg::ChannelPlaylists { channel_id, result } => {
                    self.loading_playlists.remove(&channel_id);
                    if let Err(e) = &result {
                        self.status = format!("⚠️ {e}");
                    }
                    self.channel_playlists.insert(channel_id, result);
                }
                Msg::Playlist { id, title, owner, videos, mode } => match mode {
                    PlMode::Preview => {
                        self.preview = Some(YtPlaylist { id, title, owner, videos, refreshed: now_secs() });
                        self.lib.selected = PREVIEW.into();
                        self.status.clear();
                    }
                    PlMode::Add | PlMode::Refresh => {
                        let pl = match self.lib.playlists.iter().position(|p| p.id == id) {
                            Some(i) => &mut self.lib.playlists[i],
                            None if mode == PlMode::Add => {
                                self.lib.playlists.push(YtPlaylist { id: id.clone(), ..Default::default() });
                                self.lib.playlists.last_mut().unwrap()
                            }
                            // Supprimée entre-temps : on ne la recrée pas
                            None => continue,
                        };
                        pl.title = title;
                        if !owner.is_empty() {
                            pl.owner = owner;
                        }
                        pl.videos = videos;
                        pl.refreshed = now_secs();
                        if mode == PlMode::Add {
                            self.status = format!("✅ Playlist enregistrée : {} ({} vidéos)", pl.title, pl.videos.len());
                            self.lib.selected = format!("pl:{id}");
                            self.input.clear();
                            if self.preview.as_ref().map(|p| p.id == id).unwrap_or(false) {
                                self.preview = None;
                            }
                        }
                    }
                },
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

    fn apply_op(&mut self, op: Op) {
        match op {
            Op::Save { id, owner } => {
                // Déjà regardée en aperçu : enregistrée tout de suite, sans nouvelle requête
                if let Some(p) = self.preview.take().filter(|p| p.id == id) {
                    let mut p = p;
                    if p.owner.is_empty() {
                        p.owner = owner;
                    }
                    self.status = format!("✅ Playlist enregistrée : {} ({} vidéos)", p.title, p.videos.len());
                    self.lib.selected = format!("pl:{}", p.id);
                    self.lib.playlists.push(p);
                    self.lib.save();
                } else {
                    self.status = "⏳ Enregistrement de la playlist…".into();
                    self.spawn_playlist(id, owner, PlMode::Add);
                }
            }
            Op::Delete(id) => {
                let title = self.lib.playlists.iter().find(|p| p.id == id).map(|p| p.title.clone()).unwrap_or_default();
                self.lib.playlists.retain(|p| p.id != id);
                if self.lib.selected == format!("pl:{id}") {
                    self.lib.selected.clear();
                }
                self.confirm_remove = None;
                self.status = format!("🗑️ Playlist supprimée : {title}");
                self.lib.save();
            }
            Op::Preview { id, owner } => {
                self.status = "⏳ Chargement de la playlist…".into();
                self.spawn_playlist(id, owner, PlMode::Preview);
            }
            Op::Select(sel) => {
                self.lib.selected = sel;
                self.lib.save();
            }
            Op::AskDelete(key) => self.confirm_remove = Some(key),
            Op::CancelDelete => self.confirm_remove = None,
            Op::ReloadChannel(ch) => {
                self.channel_playlists.remove(&ch);
                self.spawn_channel_playlists(ch);
            }
            Op::RefreshPlaylist(id) => {
                let owner = self.lib.playlists.iter().find(|p| p.id == id).map(|p| p.owner.clone()).unwrap_or_default();
                self.status = "⏳ Actualisation…".into();
                self.spawn_playlist(id, owner, PlMode::Refresh);
            }
            Op::ClosePreview => {
                self.preview = None;
                self.lib.selected.clear();
            }
        }
    }

    /// Volet « 📃 Playlists de la chaîne » : vérifier qu'elle en a, les enregistrer ou les supprimer
    fn render_channel_playlists(&self, ui: &mut egui::Ui, ch_id: &str, ops: &mut Vec<Op>) {
        let owner = self.channel_name(ch_id);
        egui::Frame::none()
            .fill(Color32::from_rgb(22, 16, 30))
            .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(126, 34, 206)))
            .rounding(6.0)
            .inner_margin(8.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let loading = self.loading_playlists.contains(ch_id);
                match self.channel_playlists.get(ch_id) {
                    None => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(RichText::new("Recherche des playlists de la chaîne…").size(11.5).color(Color32::GRAY));
                        });
                    }
                    Some(Err(e)) => {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(format!("⚠️ {e}")).size(11.5).color(Color32::from_rgb(251, 146, 60)));
                            if ui.add_enabled(!loading, egui::Button::new("🔄 Réessayer")).clicked() {
                                ops.push(Op::ReloadChannel(ch_id.to_string()));
                            }
                        });
                    }
                    Some(Ok(list)) => {
                        ui.horizontal_wrapped(|ui| {
                            let (msg, col) = if list.is_empty() {
                                ("❌ Cette chaîne n'a aucune playlist publique.".to_string(), Color32::from_rgb(251, 146, 60))
                            } else {
                                let s = if list.len() > 1 { "s" } else { "" };
                                (format!("✅ {} playlist{s} publique{s} sur cette chaîne", list.len()), Color32::from_rgb(74, 222, 128))
                            };
                            ui.label(RichText::new(msg).strong().size(12.0).color(col));
                            if ui.add_enabled(!loading, egui::Button::new("🔄").small()).on_hover_text("Vérifier à nouveau").clicked() {
                                ops.push(Op::ReloadChannel(ch_id.to_string()));
                            }
                            if loading {
                                ui.spinner();
                            }
                        });
                        egui::ScrollArea::vertical()
                            .id_salt(("yt_channel_playlists", ch_id))
                            .max_height(300.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                for p in list {
                                    let saved = self.is_saved_playlist(&p.id);
                                    ui.horizontal(|ui| {
                                        if !p.thumb.is_empty() {
                                            ui.add(egui::Image::new(p.thumb.as_str()).fit_to_exact_size(egui::vec2(96.0, 54.0)).rounding(4.0));
                                        }
                                        ui.vertical(|ui| {
                                            ui.add(egui::Label::new(RichText::new(&p.title).strong().size(12.0).color(Color32::WHITE)).wrap());
                                            ui.horizontal_wrapped(|ui| {
                                                if !p.count.is_empty() {
                                                    ui.label(RichText::new(&p.count).size(10.5).color(Color32::from_rgb(156, 163, 175)));
                                                }
                                                let key = format!("pl:{}", p.id);
                                                if saved {
                                                    ui.label(RichText::new("✅ Enregistrée").size(11.0).strong().color(Color32::from_rgb(74, 222, 128)));
                                                    if ui.small_button("👁 Voir").clicked() {
                                                        ops.push(Op::Select(key.clone()));
                                                    }
                                                    if self.confirm_remove.as_deref() == Some(key.as_str()) {
                                                        ui.label(RichText::new("Supprimer ?").size(11.0).color(Color32::from_rgb(251, 146, 60)));
                                                        if ui.small_button("Oui, supprimer").clicked() {
                                                            ops.push(Op::Delete(p.id.clone()));
                                                        }
                                                        if ui.small_button("Annuler").clicked() {
                                                            ops.push(Op::CancelDelete);
                                                        }
                                                    } else if ui.small_button("🗑️ Supprimer").on_hover_text("La retire de tes playlists enregistrées").clicked() {
                                                        ops.push(Op::AskDelete(key));
                                                    }
                                                } else {
                                                    let b = egui::Button::new(RichText::new("➕ Enregistrer").strong().color(Color32::WHITE))
                                                        .fill(Color32::from_rgb(126, 34, 206));
                                                    if ui.add(b).on_hover_text("L'ajoute à tes playlists, à côté de tes chaînes").clicked() {
                                                        ops.push(Op::Save { id: p.id.clone(), owner: owner.clone() });
                                                    }
                                                    if ui.small_button("👁 Voir").on_hover_text("Voir ses vidéos sans l'enregistrer").clicked() {
                                                        ops.push(Op::Preview { id: p.id.clone(), owner: owner.clone() });
                                                    }
                                                }
                                            });
                                        });
                                    });
                                    ui.add_space(3.0);
                                }
                            });
                    }
                }
            });
    }

    /// Bloc « 📺 Mes chaînes YouTube ». `current_id` : vidéo YouTube chargée sur la scène.
    pub fn render(&mut self, ui: &mut egui::Ui, current_id: &str, video_on_live: bool, paused: bool) -> Option<YtAction> {
        self.process_inbox();
        let busy = self.busy.load(Ordering::SeqCst) > 0;
        if busy {
            ui.ctx().request_repaint_after(Duration::from_millis(300));
        }
        let mut action: Option<YtAction> = None;
        let mut ops: Vec<Op> = Vec::new();

        egui::Frame::group(ui.style())
            .fill(Color32::from_rgb(28, 18, 24))
            .stroke(egui::Stroke::new(1.2_f32,Color32::from_rgb(239, 68, 68)))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("📺 MES CHAÎNES ET PLAYLISTS YOUTUBE").strong().size(13.0).color(Color32::from_rgb(252, 165, 165)));
                ui.add_space(4.0);

                // Ajout d'une chaîne ou d'une playlist (par son lien)
                ui.horizontal_wrapped(|ui| {
                    let edit = ui.add(
                        egui::TextEdit::singleline(&mut self.input)
                            .hint_text("@pseudo, adresse de chaîne ou lien de playlist")
                            .desired_width(280.0),
                    );
                    let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let input = self.input.trim().to_string();
                    let pl_id = if input.contains("list=") || input.starts_with("PL") { playlist_id_from(&input) } else { None };
                    let label = if pl_id.is_some() { "➕ Ajouter la playlist" } else { "➕ Ajouter" };
                    if (ui.add_enabled(!busy, egui::Button::new(label)).clicked() || enter) && !input.is_empty() && !busy {
                        if let Some(id) = pl_id {
                            if self.is_saved_playlist(&id) {
                                self.status = "Cette playlist est déjà enregistrée.".into();
                                self.lib.selected = format!("pl:{id}");
                            } else {
                                self.status = "⏳ Recherche de la playlist…".into();
                                self.spawn_playlist(id, String::new(), PlMode::Add);
                            }
                        } else if input.contains("list=") {
                            self.status = "⚠️ Ce lien de playlist n'est pas lisible (Mix automatique ou lien incomplet).".into();
                        } else {
                            self.status = "⏳ Recherche de la chaîne…".into();
                            self.spawn_add(input);
                        }
                    }
                    let can_refresh = !self.lib.channels.is_empty() || !self.lib.playlists.is_empty();
                    if ui
                        .add_enabled(!busy && can_refresh, egui::Button::new("🔄 Actualiser"))
                        .on_hover_text("Récupère les nouvelles vidéos de toutes les chaînes et playlists")
                        .clicked()
                    {
                        self.status = "⏳ Actualisation…".into();
                        for c in &self.lib.channels {
                            self.spawn_refresh(c.id.clone());
                        }
                        for p in &self.lib.playlists {
                            self.spawn_playlist(p.id.clone(), p.owner.clone(), PlMode::Refresh);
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

                if self.lib.channels.is_empty() && self.lib.favorites.is_empty() && self.lib.playlists.is_empty() && self.preview.is_none() {
                    ui.label(
                        RichText::new(
                            "Ajoute une chaîne (par exemple @nomdelachaine) ou colle le lien d'une playlist : \
                             ses vidéos s'afficheront ici, à lancer d'un clic.",
                        )
                        .size(11.0)
                        .color(Color32::GRAY),
                    );
                    return;
                }

                // Choix de la chaîne ou de la playlist
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let fav_label = format!("⭐ Favoris ({})", self.lib.favorites.len());
                    if ui.selectable_label(self.lib.selected == FAVORITES, fav_label).clicked() {
                        ops.push(Op::Select(FAVORITES.into()));
                    }
                    for c in &self.lib.channels {
                        let label = format!("{} ({})", if c.name.is_empty() { &c.id } else { &c.name }, c.videos.len());
                        if ui.selectable_label(self.lib.selected == c.id, label).clicked() {
                            ops.push(Op::Select(c.id.clone()));
                        }
                    }
                    for p in &self.lib.playlists {
                        let key = format!("pl:{}", p.id);
                        let label = format!("📃 {} ({})", p.title, p.videos.len());
                        if ui.selectable_label(self.lib.selected == key, label).on_hover_text("Playlist enregistrée").clicked() {
                            ops.push(Op::Select(key));
                        }
                    }
                    if let Some(p) = &self.preview {
                        if ui
                            .selectable_label(self.lib.selected == PREVIEW, format!("👁 {} (aperçu)", p.title))
                            .on_hover_text("Playlist regardée, pas encore enregistrée")
                            .clicked()
                        {
                            ops.push(Op::Select(PREVIEW.into()));
                        }
                    }
                });
                if self.lib.selected.is_empty() || (self.lib.selected == PREVIEW && self.preview.is_none()) {
                    self.lib.selected = self
                        .lib
                        .channels
                        .first()
                        .map(|c| c.id.clone())
                        .or_else(|| self.lib.playlists.first().map(|p| format!("pl:{}", p.id)))
                        .unwrap_or_else(|| FAVORITES.into());
                }

                // Recherche
                ui.horizontal_wrapped(|ui| {
                    ui.label("🔍");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .hint_text("Rechercher un titre dans toutes les chaînes et playlists")
                            .desired_width(300.0),
                    );
                    if !self.search.is_empty() && ui.small_button("✖").clicked() {
                        self.search.clear();
                    }
                });

                // Playlist affichée (enregistrée ou en aperçu)
                let sel = self.lib.selected.clone();
                let shown_playlist: Option<(YtPlaylist, bool)> = if sel == PREVIEW {
                    self.preview.clone().map(|p| (p, false))
                } else if let Some(id) = sel.strip_prefix("pl:") {
                    self.lib.playlists.iter().find(|p| p.id == id).cloned().map(|p| (p, true))
                } else {
                    None
                };

                // Vidéos à afficher
                let query = self.search.trim().to_lowercase();
                let videos: Vec<YtVideo> = if !query.is_empty() {
                    let mut all: Vec<YtVideo> = self.lib.channels.iter().flat_map(|c| c.videos.iter().cloned()).collect();
                    for v in self.lib.playlists.iter().flat_map(|p| p.videos.iter()).chain(self.lib.favorites.iter()) {
                        if !all.iter().any(|a| a.id == v.id) {
                            all.push(v.clone());
                        }
                    }
                    all.retain(|v| v.title.to_lowercase().contains(&query) || v.channel.to_lowercase().contains(&query));
                    all.sort_by(|a, b| b.published.cmp(&a.published));
                    all
                } else if sel == FAVORITES {
                    self.lib.favorites.clone()
                } else if let Some((p, _)) = &shown_playlist {
                    p.videos.clone()
                } else {
                    self.lib.channels.iter().find(|c| c.id == sel).map(|c| c.videos.clone()).unwrap_or_default()
                };
                // Lecture enchaînée possible : on regarde une playlist (pas une recherche)
                let playlist_ctx = if query.is_empty() { shown_playlist.as_ref().map(|(p, _)| p.clone()) } else { None };

                // En-tête de la sélection : chaîne (retirer, ses playlists) ou playlist (lire, enregistrer, supprimer)
                if query.is_empty() {
                    if let Some((p, saved)) = &shown_playlist {
                        ui.horizontal_wrapped(|ui| {
                            let owner = if p.owner.is_empty() { String::new() } else { format!(" · {}", p.owner) };
                            ui.label(
                                RichText::new(format!("{} {} — {} vidéos{owner}", if *saved { "📃" } else { "👁" }, p.title, p.videos.len()))
                                    .strong()
                                    .color(Color32::from_rgb(216, 180, 254)),
                            );
                        });
                        ui.horizontal_wrapped(|ui| {
                            let play_all = egui::Button::new(RichText::new("▶ Lire toute la playlist").strong().color(Color32::WHITE))
                                .fill(Color32::from_rgb(185, 28, 28));
                            if ui
                                .add_enabled(!p.videos.is_empty(), play_all)
                                .on_hover_text("Met la 1re vidéo sur le live, puis enchaîne les suivantes toutes seules")
                                .clicked()
                            {
                                action = Some(YtAction::PlayPlaylist {
                                    id: p.id.clone(),
                                    title: p.title.clone(),
                                    videos: p.videos.iter().map(|v| (v.id.clone(), v.title.clone())).collect(),
                                    start: 0,
                                });
                            }
                            let key = format!("pl:{}", p.id);
                            if *saved {
                                if ui.add_enabled(!busy, egui::Button::new("🔄").small()).on_hover_text("Actualiser cette playlist").clicked() {
                                    ops.push(Op::RefreshPlaylist(p.id.clone()));
                                }
                                if self.confirm_remove.as_deref() == Some(key.as_str()) {
                                    ui.label(RichText::new("Supprimer cette playlist de ta liste ?").size(11.0).color(Color32::from_rgb(251, 146, 60)));
                                    if ui.small_button("Oui, supprimer").clicked() {
                                        ops.push(Op::Delete(p.id.clone()));
                                    }
                                    if ui.small_button("Annuler").clicked() {
                                        ops.push(Op::CancelDelete);
                                    }
                                } else if ui.small_button("🗑️ Supprimer cette playlist").clicked() {
                                    ops.push(Op::AskDelete(key));
                                }
                            } else {
                                let b = egui::Button::new(RichText::new("➕ Enregistrer cette playlist").strong().color(Color32::WHITE))
                                    .fill(Color32::from_rgb(126, 34, 206));
                                if ui.add(b).clicked() {
                                    ops.push(Op::Save { id: p.id.clone(), owner: p.owner.clone() });
                                }
                                if ui.small_button("✖ Fermer l'aperçu").clicked() {
                                    ops.push(Op::ClosePreview);
                                }
                            }
                        });
                    } else if sel != FAVORITES {
                        // Chaîne affichée : retrait (avec confirmation) et ses playlists
                        ui.horizontal_wrapped(|ui| {
                            let open = self.show_playlists_of.as_deref() == Some(sel.as_str());
                            if ui
                                .selectable_label(open, RichText::new("📃 Playlists de la chaîne").strong())
                                .on_hover_text("Vérifie si la chaîne a des playlists publiques, pour les enregistrer ou les supprimer")
                                .clicked()
                            {
                                if open {
                                    self.show_playlists_of = None;
                                } else {
                                    self.show_playlists_of = Some(sel.clone());
                                    if !self.channel_playlists.contains_key(&sel) {
                                        ops.push(Op::ReloadChannel(sel.clone()));
                                    }
                                }
                            }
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
                        if self.show_playlists_of.as_deref() == Some(sel.as_str()) {
                            self.render_channel_playlists(ui, &sel, &mut ops);
                        }
                    }
                }

                ui.add_space(4.0);
                if videos.is_empty() {
                    let msg = if !query.is_empty() {
                        "Aucune vidéo ne correspond à ta recherche."
                    } else if sel == FAVORITES {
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
                        for (i, v) in videos.iter().enumerate() {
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
                                        let num = if playlist_ctx.is_some() { format!("{}. ", i + 1) } else { String::new() };
                                        ui.add(egui::Label::new(RichText::new(format!("{num}{}", v.title)).strong().size(12.0).color(Color32::WHITE)).wrap());
                                        let mut meta = v.channel.clone();
                                        for extra in [v.date_fr(), if v.duration.is_empty() { String::new() } else { format!("⏱ {}", v.duration) }] {
                                            if !extra.is_empty() {
                                                if !meta.is_empty() {
                                                    meta.push_str(" · ");
                                                }
                                                meta.push_str(&extra);
                                            }
                                        }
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
                                                let tip = if playlist_ctx.is_some() {
                                                    "Lit la playlist à partir de cette vidéo, puis enchaîne les suivantes"
                                                } else {
                                                    "Met cette vidéo sur le live"
                                                };
                                                if ui.add(play).on_hover_text(tip).clicked() {
                                                    action = Some(match &playlist_ctx {
                                                        Some(p) => YtAction::PlayPlaylist {
                                                            id: p.id.clone(),
                                                            title: p.title.clone(),
                                                            videos: p.videos.iter().map(|v| (v.id.clone(), v.title.clone())).collect(),
                                                            start: i,
                                                        },
                                                        None => YtAction::Play(v.id.clone(), v.title.clone()),
                                                    });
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
        for op in ops {
            self.apply_op(op);
        }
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

    /// Test réseau manuel : `cargo test --release yt_playlists -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn yt_playlists() {
        let list = fetch_channel_playlists("UCBR8-60-B28hp2BmDPdntcQ").expect("playlists de la chaîne");
        println!("{} playlists, 1re = {:?} ({}) {}", list.len(), list[0].title, list[0].count, list[0].id);
        assert!(!list.is_empty());
        let (title, videos) = fetch_playlist(&list[0].id).expect("playlist");
        println!("{title} : {} vidéos, 1re = {:?} [{}] {}", videos.len(), videos[0].title, videos[0].duration, videos[0].channel);
        assert!(!videos.is_empty());
    }

    #[test]
    fn lien_de_playlist() {
        assert_eq!(playlist_id_from("https://www.youtube.com/playlist?list=PLabcdefghijklmnopqrstuvwxyz012345").as_deref(), Some("PLabcdefghijklmnopqrstuvwxyz012345"));
        assert_eq!(playlist_id_from("https://www.youtube.com/watch?v=abc&list=PLxyz12345678&index=2").as_deref(), Some("PLxyz12345678"));
        assert_eq!(playlist_id_from("https://www.youtube.com/watch?v=abc&list=RDabc"), None);
        assert_eq!(playlist_id_from("@chaine"), None);
    }
}
