//! 2.19.0 : lecture des chats Twitch et YouTube, en plus de TikTok.
//!
//! Lecture seule. Chaque plateforme a son fil, qui envoie chaque message à la route locale `/chat_ingest`
//! (comme le pont TikTok), avec `platform` : les messages passent donc par les mêmes outils (demandes d'aide,
//! filtre anti-insultes, questions, déclencheurs, jukebox).
//! - Twitch : chat IRC officiel, connexion anonyme (`justinfanNNNN`), aucun compte.
//! Kick n'est pas pris en charge : il n'a pas d'accès public et officiel au chat utilisable depuis ce PC.
//! - YouTube : API officielle YouTube Data v3 avec la clé d'API de l'utilisateur (quota gratuit 10 000 unités/jour).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const INGEST_URL: &str = "http://127.0.0.1:8765/chat_ingest";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";
/// YouTube : une lecture du chat toutes les 10 s au moins (quota gratuit)
const YT_MIN_POLL: Duration = Duration::from_secs(10);
/// YouTube : recherche du direct de la chaîne (100 unités) toutes les 2 min, 30 min au plus
const YT_SEARCH_EVERY: Duration = Duration::from_secs(120);
const YT_SEARCH_TRIES: u32 = 15;

#[derive(Clone, Debug, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct ExtChatConfig {
    pub twitch_on: bool,
    pub twitch_channel: String,
    pub youtube_on: bool,
    /// @pseudo, adresse de la chaîne, ou adresse du direct
    pub youtube_channel: String,
    pub youtube_api_key: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ChatPlatform {
    Twitch,
    YouTube,
}

impl ChatPlatform {
    pub const ALL: [ChatPlatform; 2] = [ChatPlatform::Twitch, ChatPlatform::YouTube];
    pub fn name(self) -> &'static str {
        match self {
            ChatPlatform::Twitch => "Twitch",
            ChatPlatform::YouTube => "YouTube",
        }
    }
}

/// Pastille affichée devant un message (vide = TikTok)
pub fn badge(platform: &str) -> &'static str {
    match platform {
        "Twitch" => "🟪",
        "YouTube" => "🟥",
        _ => "",
    }
}

struct Worker {
    stop: Arc<AtomicBool>,
    /// Réglages avec lesquels le fil a été lancé (un changement relance le fil)
    params: Vec<String>,
}

#[derive(Default)]
pub struct ExtChats {
    workers: HashMap<ChatPlatform, Worker>,
    status: Arc<Mutex<HashMap<ChatPlatform, String>>>,
}

impl ExtChats {
    /// À appeler à chaque image : lance, relance ou arrête les fils selon les réglages
    pub fn sync(&mut self, cfg: &ExtChatConfig) {
        for p in ChatPlatform::ALL {
            let wanted = wanted_params(cfg, p);
            let same = matches!((&wanted, self.workers.get(&p)), (Some(w), Some(cur)) if *w == cur.params);
            if same {
                continue;
            }
            if let Some(old) = self.workers.remove(&p) {
                old.stop.store(true, Ordering::Relaxed);
            }
            match wanted {
                Some(params) => {
                    let stop = Arc::new(AtomicBool::new(false));
                    let ctx = Ctx { stop: stop.clone(), status: self.status.clone(), platform: p };
                    ctx.set("⏳ Connexion…");
                    let args = params.clone();
                    thread::spawn(move || match p {
                        ChatPlatform::Twitch => run_twitch(ctx, &args[0]),
                        ChatPlatform::YouTube => run_youtube(ctx, &args[0], &args[1]),
                    });
                    self.workers.insert(p, Worker { stop, params });
                }
                None => {
                    if let Ok(mut s) = self.status.lock() {
                        s.remove(&p);
                    }
                }
            }
        }
    }

    pub fn status(&self, p: ChatPlatform) -> Option<String> {
        self.status.lock().ok()?.get(&p).cloned()
    }

    pub fn stop_all(&mut self) {
        for (_, w) in self.workers.drain() {
            w.stop.store(true, Ordering::Relaxed);
        }
    }
}

impl Drop for ExtChats {
    fn drop(&mut self) {
        self.stop_all();
    }
}

fn wanted_params(cfg: &ExtChatConfig, p: ChatPlatform) -> Option<Vec<String>> {
    match p {
        ChatPlatform::Twitch => {
            let c = channel_name(&cfg.twitch_channel, &["twitch.tv/"]);
            (cfg.twitch_on && !c.is_empty()).then(|| vec![c.to_lowercase()])
        }

        ChatPlatform::YouTube => {
            let (c, k) = (cfg.youtube_channel.trim(), cfg.youtube_api_key.trim());
            (cfg.youtube_on && !c.is_empty() && !k.is_empty()).then(|| vec![c.to_string(), k.to_string()])
        }
    }
}

/// « https://www.twitch.tv/Pseudo/ », « @Pseudo » ou « Pseudo » → « Pseudo »
pub fn channel_name(input: &str, prefixes: &[&str]) -> String {
    let mut s = input.trim();
    for p in prefixes {
        if let Some(i) = s.find(p) {
            s = &s[i + p.len()..];
        }
    }
    s.trim_start_matches(['@', '#'])
        .split(['/', '?', '#', ' '])
        .next()
        .unwrap_or("")
        .to_string()
}

struct Ctx {
    stop: Arc<AtomicBool>,
    status: Arc<Mutex<HashMap<ChatPlatform, String>>>,
    platform: ChatPlatform,
}

impl Ctx {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
    fn set(&self, s: &str) {
        if !self.stopped() {
            if let Ok(mut m) = self.status.lock() {
                m.insert(self.platform, s.to_string());
            }
        }
    }
    /// Attend `d`, ou moins si on demande l'arrêt. Renvoie true si le fil doit s'arrêter.
    fn wait(&self, d: Duration) -> bool {
        let end = Instant::now() + d;
        while Instant::now() < end {
            if self.stopped() {
                return true;
            }
            thread::sleep(Duration::from_millis(200));
        }
        self.stopped()
    }
    fn post(&self, author: &str, handle: &str, text: &str, avatar: &str) {
        if self.stopped() || text.trim().is_empty() {
            return;
        }
        // En test : rien n'est envoyé à la régie ouverte, on affiche seulement
        if cfg!(test) {
            println!("[{}] {author} : {text}", self.platform.name());
            return;
        }
        let body = serde_json::json!({
            "type": "comment",
            "platform": self.platform.name(),
            "author": author,
            "handle": handle,
            "text": text,
            "avatar": avatar,
        });
        let _ = ureq::post(INGEST_URL)
            .timeout(Duration::from_secs(5))
            .set("Content-Type", "application/json")
            .send_string(&body.to_string());
    }
}

fn json_of(r: ureq::Response) -> Option<serde_json::Value> {
    serde_json::from_str(&r.into_string().ok()?).ok()
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(15)).user_agent(UA).build()
}

// ───────────────────────────── Twitch ─────────────────────────────

/// Une ligne IRC de Twitch → (pseudo affiché, identifiant, texte) si c'est un message du chat
pub fn parse_twitch_line(line: &str) -> Option<(String, String, String)> {
    let (tags, rest) = match line.strip_prefix('@') {
        Some(l) => l.split_once(' ')?,
        None => ("", line),
    };
    let rest = rest.strip_prefix(':')?;
    let (prefix, rest) = rest.split_once(' ')?;
    let rest = rest.strip_prefix("PRIVMSG ")?;
    let (_, text) = rest.split_once(" :")?;
    let login = prefix.split('!').next().unwrap_or("").to_string();
    let display = tags
        .split(';')
        .find_map(|t| t.strip_prefix("display-name="))
        .filter(|d| !d.is_empty())
        .map(|d| d.replace("\\s", " "))
        .unwrap_or_else(|| login.clone());
    // Action « /me »
    let text = text
        .strip_prefix("\u{1}ACTION ")
        .map(|t| t.trim_end_matches('\u{1}'))
        .unwrap_or(text);
    Some((display, login, text.to_string()))
}

fn run_twitch(ctx: Ctx, channel: &str) {
    let mut delay = 2;
    while !ctx.stopped() {
        match twitch_session(&ctx, channel) {
            Ok(()) => return,
            Err(e) => ctx.set(&format!("🔄 {e} : nouvelle tentative dans {delay} s")),
        }
        if ctx.wait(Duration::from_secs(delay)) {
            return;
        }
        delay = (delay * 2).min(60);
    }
}

fn twitch_session(ctx: &Ctx, channel: &str) -> Result<(), String> {
    let mut sock = TcpStream::connect("irc.chat.twitch.tv:6667").map_err(|_| "Twitch injoignable".to_string())?;
    sock.set_read_timeout(Some(Duration::from_millis(500))).ok();
    let nick = format!("justinfan{}", 10000 + (std::process::id() % 80000));
    let hello = format!("CAP REQ :twitch.tv/tags\r\nNICK {nick}\r\nJOIN #{channel}\r\n");
    sock.write_all(hello.as_bytes()).map_err(|_| "connexion coupée".to_string())?;
    let mut pending: Vec<u8> = Vec::new();
    let mut buf = [0u8; 8192];
    let mut last_data = Instant::now();
    loop {
        if ctx.stopped() {
            let _ = sock.write_all(format!("PART #{channel}\r\n").as_bytes());
            return Ok(());
        }
        match sock.read(&mut buf) {
            Ok(0) => return Err("connexion fermée par Twitch".into()),
            Ok(n) => {
                last_data = Instant::now();
                pending.extend_from_slice(&buf[..n]);
                while let Some(pos) = pending.windows(2).position(|w| w == b"\r\n") {
                    let line: Vec<u8> = pending.drain(..pos + 2).collect();
                    let line = String::from_utf8_lossy(&line[..pos]).to_string();
                    if let Some(rest) = line.strip_prefix("PING") {
                        let _ = sock.write_all(format!("PONG{rest}\r\n").as_bytes());
                    } else if line.contains(" 366 ") {
                        ctx.set(&format!("🟢 Chat de twitch.tv/{channel} connecté"));
                    } else if line.contains(" NOTICE ") && line.contains("msg_channel_suspended") {
                        ctx.set("❌ Chaîne Twitch introuvable ou suspendue");
                    } else if let Some((author, handle, text)) = parse_twitch_line(&line) {
                        ctx.post(&author, &handle, &text, "");
                    }
                }
            }
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
                // Twitch envoie un PING toutes les ~5 min : sans rien depuis 7 min, la connexion est morte
                if last_data.elapsed() > Duration::from_secs(420) {
                    return Err("plus de nouvelles de Twitch".into());
                }
            }
            Err(_) => return Err("connexion coupée".into()),
        }
    }
}

// ───────────────────────────── YouTube (API officielle) ─────────────────────────────

#[derive(Debug, PartialEq)]
pub enum YtTarget {
    Video(String),
    ChannelId(String),
    Handle(String),
}

/// Ce que l'utilisateur a collé : adresse du direct, de la chaîne, @pseudo ou identifiant UC…
pub fn yt_target(input: &str) -> Option<YtTarget> {
    let s = input.trim();
    let id_after = |marker: &str| -> Option<String> {
        let i = s.find(marker)? + marker.len();
        let id: String = s[i..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
        (id.len() == 11).then_some(id)
    };
    for m in ["watch?v=", "&v=", "youtu.be/", "/live/", "/shorts/"] {
        if let Some(id) = id_after(m) {
            return Some(YtTarget::Video(id));
        }
    }
    if let Some(i) = s.find("/channel/") {
        let id = channel_name(&s[i + 9..], &[]);
        return (!id.is_empty()).then_some(YtTarget::ChannelId(id));
    }
    if s.starts_with("UC") && s.len() == 24 && !s.contains(' ') {
        return Some(YtTarget::ChannelId(s.to_string()));
    }
    let h = channel_name(s, &["youtube.com/"]);
    (!h.is_empty()).then(|| YtTarget::Handle(format!("@{}", h.trim_start_matches('@'))))
}

/// Explication en français d'une erreur de l'API YouTube
fn yt_error(e: ureq::Error) -> (String, bool) {
    match e {
        ureq::Error::Status(code, r) => {
            let v: serde_json::Value = json_of(r).unwrap_or_default();
            let reason = v["error"]["errors"][0]["reason"].as_str().unwrap_or("").to_string();
            let msg = v["error"]["message"].as_str().unwrap_or("").to_string();
            let txt = match reason.as_str() {
                "quotaExceeded" | "dailyLimitExceeded" => "❌ Quota YouTube du jour épuisé (il revient à 9 h, heure de Paris)".into(),
                "keyInvalid" | "badRequest" if msg.contains("API key") => "❌ Clé d'API YouTube refusée : vérifie-la".into(),
                "accessNotConfigured" | "SERVICE_DISABLED" => "❌ Active « YouTube Data API v3 » dans ton projet Google Cloud".into(),
                "liveChatEnded" => "⏹ Le direct YouTube est terminé".into(),
                "liveChatDisabled" => "❌ Le chat est désactivé sur ce direct YouTube".into(),
                "liveChatNotFound" => "⏹ Chat du direct introuvable (direct terminé ?)".into(),
                "forbidden" => "❌ YouTube refuse la lecture de ce chat".into(),
                _ if msg.contains("API key") => "❌ Clé d'API YouTube refusée : vérifie-la".into(),
                _ if msg.contains("has not been used") || msg.contains("is disabled") => {
                    "❌ Active « YouTube Data API v3 » dans ton projet Google Cloud".into()
                }
                _ => format!("❌ YouTube refuse ({code}) {msg}"),
            };
            // Erreurs qui ne passeront pas toutes seules (on arrête)
            let fatal = !matches!(reason.as_str(), "liveChatEnded" | "liveChatNotFound" | "") || txt.contains("Clé") || txt.contains("Active");
            (txt, fatal)
        }
        _ => ("🔄 YouTube injoignable : nouvelle tentative".into(), false),
    }
}

const YT_API: &str = "https://www.googleapis.com/youtube/v3";

fn yt_get(agent: &ureq::Agent, path: &str, query: &[(&str, &str)], key: &str) -> Result<serde_json::Value, ureq::Error> {
    let mut req = agent.get(&format!("{YT_API}/{path}")).query("key", key);
    for (k, v) in query {
        req = req.query(k, v);
    }
    let r = req.call()?;
    let raw = r.into_string()?;
    Ok(serde_json::from_str(&raw).unwrap_or_default())
}

/// Chat du direct d'une vidéo (1 unité)
fn yt_chat_of_video(agent: &ureq::Agent, video: &str, key: &str) -> Result<Option<String>, ureq::Error> {
    let v = yt_get(agent, "videos", &[("part", "liveStreamingDetails"), ("id", video)], key)?;
    Ok(v["items"][0]["liveStreamingDetails"]["activeLiveChatId"].as_str().map(String::from))
}

fn run_youtube(ctx: Ctx, input: &str, key: &str) {
    let agent = agent();
    let Some(target) = yt_target(input) else {
        ctx.set("❌ Indique ta chaîne YouTube (@pseudo) ou l'adresse du direct");
        return;
    };
    loop {
        // 1. Trouver le chat du direct
        let mut tries = 0;
        let chat_id = loop {
            if ctx.stopped() {
                return;
            }
            let found: Result<Option<String>, ureq::Error> = (|| match &target {
                YtTarget::Video(v) => yt_chat_of_video(&agent, v, key),
                YtTarget::ChannelId(_) | YtTarget::Handle(_) => {
                    let channel_id = match &target {
                        YtTarget::ChannelId(c) => c.clone(),
                        YtTarget::Handle(h) => {
                            // 1 unité
                            let v = yt_get(&agent, "channels", &[("part", "id"), ("forHandle", h)], key)?;
                            match v["items"][0]["id"].as_str() {
                                Some(id) => id.to_string(),
                                None => return Ok(Some(String::new())), // chaîne introuvable
                            }
                        }
                        _ => unreachable!(),
                    };
                    // Direct en cours de la chaîne : 100 unités
                    let v = yt_get(
                        &agent,
                        "search",
                        &[("part", "id"), ("channelId", &channel_id), ("eventType", "live"), ("type", "video"), ("maxResults", "1")],
                        key,
                    )?;
                    match v["items"][0]["id"]["videoId"].as_str() {
                        Some(video) => yt_chat_of_video(&agent, video, key),
                        None => Ok(None),
                    }
                }
            })();
            match found {
                Ok(Some(id)) if id.is_empty() => {
                    ctx.set("❌ Chaîne YouTube introuvable : vérifie le @pseudo");
                    return;
                }
                Ok(Some(id)) => break id,
                Ok(None) => {
                    tries += 1;
                    if matches!(target, YtTarget::Video(_)) {
                        ctx.set("⏳ Cette vidéo n'est pas un direct en cours : nouvel essai dans 1 min");
                        if ctx.wait(Duration::from_secs(60)) {
                            return;
                        }
                        continue;
                    }
                    if tries >= YT_SEARCH_TRIES {
                        ctx.set("⏸ Aucun direct trouvé sur ta chaîne depuis 30 min : décoche puis recoche pour réessayer");
                        return;
                    }
                    ctx.set("⏳ Pas encore de direct sur ta chaîne : nouvel essai dans 2 min");
                    if ctx.wait(YT_SEARCH_EVERY) {
                        return;
                    }
                }
                Err(e) => {
                    let (txt, fatal) = yt_error(e);
                    ctx.set(&txt);
                    if fatal || ctx.wait(Duration::from_secs(60)) {
                        return;
                    }
                }
            }
        };

        // 2. Lire le chat (environ 5 unités par lecture)
        let mut page: Option<String> = None;
        let mut first = true;
        loop {
            if ctx.stopped() {
                return;
            }
            let mut q = vec![("liveChatId", chat_id.as_str()), ("part", "snippet,authorDetails"), ("maxResults", "200")];
            if let Some(p) = &page {
                q.push(("pageToken", p.as_str()));
            }
            match yt_get(&agent, "liveChat/messages", &q, key) {
                Ok(v) => {
                    if !first {
                        for (author, handle, text, avatar) in parse_yt_messages(&v) {
                            ctx.post(&author, &handle, &text, &avatar);
                        }
                    } else {
                        ctx.set("🟢 Chat du direct YouTube connecté");
                    }
                    first = false;
                    page = v["nextPageToken"].as_str().map(String::from);
                    if v["offlineAt"].is_string() {
                        ctx.set("⏹ Le direct YouTube est terminé");
                        break;
                    }
                    let ms = v["pollingIntervalMillis"].as_u64().unwrap_or(0);
                    if ctx.wait(YT_MIN_POLL.max(Duration::from_millis(ms))) {
                        return;
                    }
                }
                Err(e) => {
                    let (txt, fatal) = yt_error(e);
                    ctx.set(&txt);
                    if fatal {
                        return;
                    }
                    if txt.starts_with('⏹') {
                        break;
                    }
                    if ctx.wait(Duration::from_secs(30)) {
                        return;
                    }
                }
            }
        }
        // Direct terminé : on cherche le suivant dans 2 min (sauf adresse de vidéo précise)
        if matches!(target, YtTarget::Video(_)) || ctx.wait(YT_SEARCH_EVERY) {
            return;
        }
    }
}

/// Messages d'une réponse liveChatMessages.list : (pseudo, identifiant de chaîne, texte, photo)
pub fn parse_yt_messages(v: &serde_json::Value) -> Vec<(String, String, String, String)> {
    v["items"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or(&[])
        .iter()
        .filter(|m| matches!(m["snippet"]["type"].as_str(), Some("textMessageEvent" | "superChatEvent")))
        .filter_map(|m| {
            let text = m["snippet"]["displayMessage"].as_str()?.to_string();
            let a = &m["authorDetails"];
            Some((
                a["displayName"].as_str().unwrap_or("Spectateur").trim_start_matches('@').to_string(),
                a["channelId"].as_str().unwrap_or("").to_string(),
                text,
                a["profileImageUrl"].as_str().unwrap_or("").to_string(),
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noms_de_chaines() {
        assert_eq!(channel_name("https://www.twitch.tv/LeByb/", &["twitch.tv/"]), "LeByb");
        assert_eq!(channel_name("@lebyb", &["twitch.tv/"]), "lebyb");
        assert_eq!(channel_name("twitch.tv/lebyb?x=1", &["twitch.tv/"]), "lebyb");
        assert_eq!(yt_target("https://www.youtube.com/watch?v=4t4AQ15yj1M&t=3"), Some(YtTarget::Video("4t4AQ15yj1M".into())));
        assert_eq!(yt_target("https://youtube.com/live/4t4AQ15yj1M?si=x"), Some(YtTarget::Video("4t4AQ15yj1M".into())));
        assert_eq!(yt_target("https://www.youtube.com/@LeByb/streams"), Some(YtTarget::Handle("@LeByb".into())));
        assert_eq!(yt_target("lebyb"), Some(YtTarget::Handle("@lebyb".into())));
        assert_eq!(
            yt_target("https://www.youtube.com/channel/UCabcdefghijklmnopqrstuv"),
            Some(YtTarget::ChannelId("UCabcdefghijklmnopqrstuv".into()))
        );
        assert_eq!(yt_target("  "), None);
    }

    #[test]
    fn lit_une_ligne_twitch() {
        let l = "@badge-info=;color=#FF0000;display-name=Jean\\sPaul;id=1 :jeanpaul!jeanpaul@jeanpaul.tmi.twitch.tv PRIVMSG #lebyb :Salut tout le monde ?";
        assert_eq!(parse_twitch_line(l), Some(("Jean Paul".into(), "jeanpaul".into(), "Salut tout le monde ?".into())));
        let me = ":bob!bob@bob.tmi.twitch.tv PRIVMSG #lebyb :\u{1}ACTION danse\u{1}";
        assert_eq!(parse_twitch_line(me), Some(("bob".into(), "bob".into(), "danse".into())));
        assert_eq!(parse_twitch_line(":tmi.twitch.tv 366 justinfan1 #lebyb :End of /NAMES list"), None);
        assert_eq!(parse_twitch_line("PING :tmi.twitch.tv"), None);
    }

    #[test]
    fn lit_les_messages_youtube() {
        let y = serde_json::json!({"items": [
            {"snippet": {"type": "textMessageEvent", "displayMessage": "Bonjour ?"}, "authorDetails": {"displayName": "@Marie", "channelId": "UC1", "profileImageUrl": "https://x/p.jpg"}},
            {"snippet": {"type": "newSponsorEvent", "displayMessage": "membre"}, "authorDetails": {"displayName": "Z"}}
        ]});
        assert_eq!(parse_yt_messages(&y), vec![("Marie".into(), "UC1".into(), "Bonjour ?".into(), "https://x/p.jpg".into())]);
    }

    /// Essai réel, lecture seule (rien n'est envoyé à la régie) : `EXT_CHAT_TWITCH=chaine cargo test … ext_chat_reel -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn ext_chat_reel() {
        let mut chats = ExtChats::default();
        let cfg = ExtChatConfig {
            twitch_on: true,
            twitch_channel: std::env::var("EXT_CHAT_TWITCH").unwrap_or_default(),

            ..Default::default()
        };
        chats.sync(&cfg);
        thread::sleep(Duration::from_secs(12));
        for p in ChatPlatform::ALL {
            println!("{:?} → {:?}", p, chats.status(p));
        }
        chats.stop_all();
    }
}
