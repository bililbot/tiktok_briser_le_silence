//! Moteur de diffusion (2.9.0) : envoie l'image d'une fenêtre (TikTok LIVE Studio par défaut)
//! et le son du PC + micro vers une ou plusieurs plateformes (YouTube, Kick, Facebook…), sans OBS.
//!
//! - Image : FFmpeg (≥ 8) capture la fenêtre avec Windows Graphics Capture (filtre `gfxcapture`),
//!   ce qui marche même quand elle est cachée derrière d'autres fenêtres, mais pas quand elle est réduite :
//!   le moteur la réaffiche donc sans lui donner le focus.
//! - Son : la régie capte elle-même le son du PC (WASAPI « loopback ») et le micro par défaut,
//!   et les envoie à FFmpeg en PCM brut par deux connexions TCP locales (127.0.0.1).
//!   Les blancs (le loopback ne fournit rien quand le PC est muet) sont comblés par du silence
//!   calé sur l'horloge, pour que le son reste synchronisé.
//! - Les clés de stream ne s'affichent jamais : elles sont masquées dans le journal de FFmpeg.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::Media::Audio::{
    eCapture, eConsole, eMultimedia, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator,
    MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX, WAVEFORMATEXTENSIBLE,
};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED};

use crate::stream_config::{tiktok_studio_window, StreamConfig};
use crate::{app_path, CREATE_NO_WINDOW};

pub const PREVIEW_FILE: &str = "stream_apercu.png";

// ───────────────────────────── FFmpeg ─────────────────────────────

/// Cherche un ffmpeg.exe sur ce PC : dossier de la régie, PATH, puis celui installé avec Python (imageio-ffmpeg)
pub fn detect_ffmpeg() -> Option<String> {
    let mut candidates: Vec<PathBuf> = vec![app_path("ffmpeg.exe"), app_path(r"ffmpeg\bin\ffmpeg.exe")];
    if let Ok(path) = std::env::var("PATH") {
        for dir in path.split(';').filter(|d| !d.trim().is_empty()) {
            candidates.push(PathBuf::from(dir.trim()).join("ffmpeg.exe"));
        }
    }
    let mut python_roots: Vec<PathBuf> = Vec::new();
    if let Ok(appdata) = std::env::var("APPDATA") {
        python_roots.push(PathBuf::from(appdata).join("Python"));
    }
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        python_roots.push(PathBuf::from(local).join(r"Programs\Python"));
    }
    for root in python_roots {
        let Ok(entries) = std::fs::read_dir(&root) else { continue };
        for e in entries.flatten() {
            for sub in [r"site-packages\imageio_ffmpeg\binaries", r"Lib\site-packages\imageio_ffmpeg\binaries"] {
                let Ok(bins) = std::fs::read_dir(e.path().join(sub)) else { continue };
                let mut found: Vec<PathBuf> = bins
                    .flatten()
                    .map(|b| b.path())
                    .filter(|p| {
                        let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                        n.starts_with("ffmpeg") && n.ends_with(".exe")
                    })
                    .collect();
                found.sort();
                candidates.extend(found.into_iter().rev());
            }
        }
    }
    candidates
        .into_iter()
        .find(|p| p.is_file() && ffmpeg_can_capture_windows(&p.to_string_lossy()))
        .map(|p| p.to_string_lossy().to_string())
}

/// Vrai si ce FFmpeg sait capturer une fenêtre (filtre gfxcapture, FFmpeg 8 ou plus)
pub fn ffmpeg_can_capture_windows(ffmpeg: &str) -> bool {
    Command::new(ffmpeg)
        .args(["-hide_banner", "-filters"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("gfxcapture"))
        .unwrap_or(false)
}

/// Le FFmpeg à utiliser : celui choisi dans l'onglet, sinon celui détecté
pub fn resolve_ffmpeg(cfg: &StreamConfig) -> Option<String> {
    let custom = cfg.ffmpeg_path.trim().trim_matches('"');
    if !custom.is_empty() && std::path::Path::new(custom).is_file() {
        return Some(custom.to_string());
    }
    detect_ffmpeg()
}

// ───────────────────────────── Fenêtre capturée ─────────────────────────────

/// Fenêtre visible dont le titre est exactement `title` (les fenêtres cachées du même nom sont ignorées,
/// car Windows refuse de les capturer)
pub fn find_visible_window(title: &str) -> Option<HWND> {
    use windows::Win32::Foundation::{BOOL, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextW, IsWindowVisible};
    struct Search {
        title: Vec<u16>,
        found: Option<HWND>,
    }
    unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let s = &mut *(lparam.0 as *mut Search);
        let mut buf = [0u16; 256];
        let len = GetWindowTextW(hwnd, &mut buf) as usize;
        if len == s.title.len() && buf[..len] == s.title[..] && IsWindowVisible(hwnd).as_bool() {
            s.found = Some(hwnd);
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut s = Search { title: title.encode_utf16().collect(), found: None };
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&mut s as *mut _ as isize));
    }
    s.found
}

fn find_window_by_title(title: &str) -> Option<HWND> {
    find_visible_window(title)
}

/// La fenêtre à capturer selon la source choisie, et son nom pour les messages
pub fn capture_target(cfg: &StreamConfig) -> (Option<HWND>, &'static str) {
    match cfg.capture_source.as_str() {
        "scene_16_9" => (find_window_by_title("STUDIO_LIVE_TIKTOK 16:9"), "la scène 16:9"),
        "scene_9_16" => (find_window_by_title("STUDIO_LIVE_TIKTOK 9:16"), "la scène 9:16"),
        _ => (tiktok_studio_window(), "TikTok LIVE Studio"),
    }
}

fn is_minimized(hwnd: HWND) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::IsIconic;
    unsafe { IsIconic(hwnd).as_bool() }
}

/// Réaffiche une fenêtre réduite sans lui donner le focus (une fenêtre réduite ne donne aucune image)
pub fn unminimize(hwnd: HWND) {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, ShowWindow, SC_RESTORE, SW_SHOWNOACTIVATE, WM_SYSCOMMAND};
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        if is_minimized(hwnd) {
            // TikTok LIVE Studio (Electron) ignore ShowWindow venant d'un autre programme,
            // mais accepte la commande « Restaurer » de son menu système
            let _ = PostMessageW(hwnd, WM_SYSCOMMAND, WPARAM(SC_RESTORE as usize), LPARAM(0));
        }
    }
}

/// Réaffiche la fenêtre et attend (au plus 2 s) qu'elle ne soit plus réduite
fn unminimize_and_wait(hwnd: HWND) {
    unminimize(hwnd);
    let t = Instant::now();
    while is_minimized(hwnd) && t.elapsed() < Duration::from_secs(2) {
        thread::sleep(Duration::from_millis(50));
    }
    thread::sleep(Duration::from_millis(300));
}

/// Source FFmpeg : la fenêtre, recadrée de `crop` pixels (gauche, haut, droite, bas)
fn gfxcapture_source(hwnd: HWND, fps: u32, crop: [u32; 4]) -> String {
    let mut s = format!("gfxcapture=hwnd={}:max_framerate={}:capture_cursor=0", hwnd.0 as usize, fps);
    for (name, v) in [("crop_left", crop[0]), ("crop_top", crop[1]), ("crop_right", crop[2]), ("crop_bottom", crop[3])] {
        if v > 0 {
            s.push_str(&format!(":{name}={v}"));
        }
    }
    s
}

fn manual_crop(cfg: &StreamConfig) -> [u32; 4] {
    [cfg.crop_left, cfg.crop_top, cfg.crop_right, cfg.crop_bottom]
}

/// Une image de toute la fenêtre (sans recadrage), en PNG sans perte, en 8 s au plus
fn grab_window(ffmpeg: &str, hwnd: HWND) -> Option<image::RgbaImage> {
    let mut child = Command::new(ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-filter_complex"])
        .arg(format!("{},hwdownload,format=bgra", gfxcapture_source(hwnd, 10, [0; 4])))
        .args(["-frames:v", "1", "-f", "image2pipe", "-c:v", "png", "pipe:1"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = out.read_to_end(&mut buf);
        let _ = tx.send(buf);
    });
    let png = match rx.recv_timeout(Duration::from_secs(8)) {
        Ok(b) => b,
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
    };
    let _ = child.wait();
    image::load_from_memory(&png).ok().map(|i| i.to_rgba8())
}

/// Recadrage à utiliser : celui trouvé tout seul dans TikTok LIVE Studio (2.17.0), sinon celui réglé à la main.
/// Renvoie aussi un message pour la régie.
fn effective_crop(ffmpeg: &str, hwnd: HWND, cfg: &StreamConfig) -> ([u32; 4], String) {
    if !cfg.auto_crop || cfg.capture_source != "tiktok_studio" {
        return (manual_crop(cfg), String::new());
    }
    match grab_window(ffmpeg, hwnd).and_then(|img| crate::live_canvas::find_live_canvas(&img)) {
        Some(c) => (c, format!("🎯 Image du live trouvée dans TikTok LIVE Studio (recadrage {} · {} · {} · {} px)", c[0], c[1], c[2], c[3])),
        None => (
            manual_crop(cfg),
            "⚠️ Image du live introuvable dans TikTok LIVE Studio : recadrage réglé à la main utilisé. Vérifie que l'aperçu du live est bien visible au milieu de la fenêtre.".into(),
        ),
    }
}

// ───────────────────────────── Son ─────────────────────────────

#[derive(Clone, Copy, PartialEq)]
enum SampleKind {
    F32,
    I16,
    I32,
}

#[derive(Clone, Copy, PartialEq)]
enum AudioSource {
    PcSound,
    Mic,
}

struct OpenedAudio {
    client: IAudioClient,
    capture: IAudioCaptureClient,
    channels: usize,
    rate: u32,
    kind: SampleKind,
}

unsafe fn open_audio(src: AudioSource) -> windows::core::Result<Option<OpenedAudio>> {
    let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let flow = if src == AudioSource::PcSound { eRender } else { eCapture };
    let device = enumerator
        .GetDefaultAudioEndpoint(flow, eConsole)
        .or_else(|_| enumerator.GetDefaultAudioEndpoint(flow, eMultimedia))?;
    let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
    let fmt_ptr = client.GetMixFormat()?;
    let fmt: WAVEFORMATEX = *fmt_ptr;
    let channels = fmt.nChannels.max(1) as usize;
    let rate = fmt.nSamplesPerSec.max(8000);
    let bits = fmt.wBitsPerSample;
    let tag = if fmt.wFormatTag == 0xFFFE {
        let ext: WAVEFORMATEXTENSIBLE = std::ptr::read_unaligned(fmt_ptr as *const WAVEFORMATEXTENSIBLE);
        ext.SubFormat.data1 as u16
    } else {
        fmt.wFormatTag
    };
    let kind = match (tag, bits) {
        (3, 32) => Some(SampleKind::F32),
        (1, 16) => Some(SampleKind::I16),
        (1, 32) => Some(SampleKind::I32),
        _ => None,
    };
    let flags = if src == AudioSource::PcSound { AUDCLNT_STREAMFLAGS_LOOPBACK } else { 0 };
    let init = client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 1_000_000, 0, fmt_ptr, None);
    CoTaskMemFree(Some(fmt_ptr as *const _));
    init?;
    let Some(kind) = kind else { return Ok(None) };
    let capture: IAudioCaptureClient = client.GetService()?;
    client.Start()?;
    Ok(Some(OpenedAudio { client, capture, channels, rate, kind }))
}

/// Lit tout ce que Windows a capturé et l'ajoute à `out` en stéréo flottante entrelacée
unsafe fn drain_audio(a: &OpenedAudio, out: &mut Vec<f32>) -> windows::core::Result<()> {
    loop {
        if a.capture.GetNextPacketSize()? == 0 {
            return Ok(());
        }
        let mut data: *mut u8 = std::ptr::null_mut();
        let mut frames: u32 = 0;
        let mut flags: u32 = 0;
        a.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
        let n = frames as usize;
        let ch = a.channels;
        if flags & 0x2 != 0 || data.is_null() {
            out.extend(std::iter::repeat(0.0).take(n * 2));
        } else {
            let sample = |i: usize| -> f32 {
                match a.kind {
                    SampleKind::F32 => *(data as *const f32).add(i),
                    SampleKind::I16 => *(data as *const i16).add(i) as f32 / 32768.0,
                    SampleKind::I32 => *(data as *const i32).add(i) as f32 / 2_147_483_648.0,
                }
            };
            for f in 0..n {
                let l = sample(f * ch);
                let r = if ch > 1 { sample(f * ch + 1) } else { l };
                out.push(l);
                out.push(r);
            }
        }
        a.capture.ReleaseBuffer(frames)?;
    }
}

/// Fil d'un flux audio : ouvre le périphérique, annonce sa fréquence, attend FFmpeg puis envoie le son
fn spawn_audio_feeder(src: AudioSource, listener: TcpListener, stop: Arc<AtomicBool>, rate_tx: mpsc::Sender<u32>) {
    thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let mut audio = unsafe { open_audio(src) }.ok().flatten();
        let rate = audio.as_ref().map(|a| a.rate).unwrap_or(48_000);
        let _ = rate_tx.send(rate);

        // Attente de la connexion de FFmpeg (abandon si la diffusion est arrêtée entre-temps)
        let _ = listener.set_nonblocking(true);
        let wait_start = Instant::now();
        let mut stream: TcpStream = loop {
            if stop.load(Ordering::Relaxed) || wait_start.elapsed() > Duration::from_secs(20) {
                return;
            }
            match listener.accept() {
                Ok((s, _)) => break s,
                Err(_) => thread::sleep(Duration::from_millis(20)),
            }
        };
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_nodelay(true);

        let start = Instant::now();
        let rate_f = rate as f64;
        let mut written: u64 = 0;
        let mut buf: Vec<f32> = Vec::with_capacity(rate as usize);
        let mut bytes: Vec<u8> = Vec::with_capacity(rate as usize * 8);
        while !stop.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(10));
            buf.clear();
            if let Some(a) = audio.as_ref() {
                if unsafe { drain_audio(a, &mut buf) }.is_err() {
                    // Périphérique débranché ou changé : on continue en silence
                    unsafe {
                        let _ = a.client.Stop();
                    }
                    audio = None;
                }
            }
            let expected = start.elapsed().as_secs_f64() * rate_f;
            let mut frames = (buf.len() / 2) as u64;
            // Trop d'avance (horloge de la carte son plus rapide) : on jette ce paquet
            if (written + frames) as f64 > expected + rate_f * 0.5 {
                continue;
            }
            // Retard (pas de son capté) : on comble avec du silence, en gardant 20 ms de marge
            let behind = expected - rate_f * 0.02 - (written + frames) as f64;
            if behind > rate_f * 0.04 {
                let pad = behind as u64;
                buf.extend(std::iter::repeat(0.0).take(pad as usize * 2));
                frames += pad;
            }
            if frames == 0 {
                continue;
            }
            bytes.clear();
            for s in &buf {
                bytes.extend_from_slice(&s.clamp(-1.0, 1.0).to_le_bytes());
            }
            if stream.write_all(&bytes).is_err() {
                break; // FFmpeg s'est arrêté
            }
            written += frames;
        }
        if let Some(a) = audio {
            unsafe {
                let _ = a.client.Stop();
            }
        }
    });
}

// ───────────────────────────── Moteur ─────────────────────────────

#[derive(Clone, PartialEq)]
pub enum EngineStatus {
    Idle,
    Starting,
    Live,
    Failed(String),
}

#[derive(Default)]
pub struct EngineShared {
    /// Dernière ligne de statistiques de FFmpeg (frame=… fps=… bitrate=…)
    pub stats: String,
    /// Derniers messages de FFmpeg (clés masquées)
    pub log: VecDeque<String>,
    pub got_frames: bool,
    pub preview_status: String,
    pub preview_version: u32,
    /// Résultat du recadrage automatique (2.17.0)
    pub auto_crop_status: String,
    /// Dernier recadrage trouvé tout seul (gauche, haut, droite, bas)
    pub auto_crop: Option<[u32; 4]>,
}

pub struct StreamEngine {
    child: Option<Child>,
    stop_flag: Arc<AtomicBool>,
    started: Option<Instant>,
    pub status: EngineStatus,
    pub shared: Arc<Mutex<EngineShared>>,
    pub destinations_label: String,
    capture_hwnd: Option<HWND>,
    last_window_check: Instant,
    pub window_restored_count: u32,
}

impl Default for StreamEngine {
    fn default() -> Self {
        Self {
            child: None,
            stop_flag: Arc::new(AtomicBool::new(false)),
            started: None,
            status: EngineStatus::Idle,
            shared: Arc::new(Mutex::new(EngineShared::default())),
            destinations_label: String::new(),
            capture_hwnd: None,
            last_window_check: Instant::now(),
            window_restored_count: 0,
        }
    }
}

/// Plateformes diffusées (2.18.0 : toutes celles cochées et prêtes, une ou plusieurs à la fois)
pub fn live_destinations(cfg: &StreamConfig) -> Vec<(String, String, String)> {
    ready_destinations(cfg)
        .map(|d| {
            let url = format!("{}/{}", d.server_url.trim().trim_end_matches('/'), d.stream_key.trim());
            (d.name.clone(), url, d.stream_key.trim().to_string())
        })
        .collect()
}

fn ready_destinations(cfg: &StreamConfig) -> impl Iterator<Item = &crate::stream_config::StreamDestination> {
    cfg.destinations
        .iter()
        .filter(|d| d.enabled)
        .filter(|d| !d.server_url.trim().is_empty() && !d.stream_key.trim().is_empty())
}

/// Débits réellement envoyés : une seule image encodée part vers toutes les plateformes, donc on reste
/// sous la limite de la plus exigeante. Renvoie (vidéo, audio, explication si un débit a été baissé).
pub fn effective_bitrates(cfg: &StreamConfig) -> (u32, u32, Option<String>) {
    let mut v = cfg.video_kbps;
    let mut a = cfg.audio_kbps;
    let mut why = Vec::new();
    for d in ready_destinations(cfg) {
        if d.platform.max_video_kbps() < v {
            v = d.platform.max_video_kbps();
            why.push(format!("vidéo {} kbit/s au plus pour {}", v, d.name));
        }
        if d.platform.max_audio_kbps() < a {
            a = d.platform.max_audio_kbps();
            why.push(format!("son {} kbit/s au plus pour {}", a, d.name));
        }
    }
    (v, a, (!why.is_empty()).then(|| why.join(", ")))
}

fn mask(line: &str, secrets: &[String]) -> String {
    let mut s = line.to_string();
    for k in secrets.iter().filter(|k| k.len() >= 4) {
        s = s.replace(k.as_str(), "••••");
    }
    s
}

fn encoder_args(cfg: &StreamConfig) -> Vec<String> {
    let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let mut a = match cfg.encoder.as_str() {
        "nvenc" => v(&["-c:v", "h264_nvenc", "-preset", "p5", "-rc", "cbr"]),
        "qsv" => v(&["-c:v", "h264_qsv", "-preset", "medium"]),
        "x264" => v(&["-c:v", "libx264", "-preset", "veryfast", "-tune", "zerolatency"]),
        _ => v(&["-c:v", "h264_amf", "-usage", "transcoding", "-rc", "cbr", "-quality", "quality"]),
    };
    let (k, _, _) = effective_bitrates(cfg);
    // Recommandations Kick / Facebook / YouTube : H.264 High, débit constant, une image clé toutes les 2 s
    // (forcée, quel que soit l'encodeur), niveau 4.1 en 30 i/s (4.2 au-delà)
    let level = if cfg.fps > 30 { "4.2" } else { "4.1" };
    a.extend(v(&[
        "-profile:v",
        "high",
        "-level",
        level,
        "-b:v",
        &format!("{k}k"),
        "-maxrate",
        &format!("{k}k"),
        "-bufsize",
        &format!("{}k", k * 2),
        "-g",
        &format!("{}", cfg.fps * 2),
        "-force_key_frames",
        "expr:gte(t,n_forced*2)",
    ]));
    a
}

fn output_size(cfg: &StreamConfig) -> (u32, u32) {
    let (w, h) = match cfg.resolution.as_str() {
        "1280x720" => (1280, 720),
        _ => (1920, 1080),
    };
    if cfg.layout == "vertical" {
        (h, w)
    } else {
        (w, h)
    }
}

impl StreamEngine {
    pub fn is_running(&self) -> bool {
        self.child.is_some()
    }

    pub fn elapsed(&self) -> Option<Duration> {
        self.started.map(|s| s.elapsed())
    }

    pub fn start(&mut self, cfg: &StreamConfig) -> Result<(), String> {
        if self.child.is_some() {
            return Ok(());
        }
        let ffmpeg = resolve_ffmpeg(cfg).ok_or_else(|| {
            "FFmpeg introuvable (il faut la version 8 ou plus) : indique son emplacement dans le bloc « Moteur de diffusion ».".to_string()
        })?;
        let dests = live_destinations(cfg);
        if dests.is_empty() {
            return Err("Aucune plateforme prête : dans « Plateformes », coche au moins une plateforme et remplis son serveur et sa clé.".into());
        }
        let (hwnd, what) = capture_target(cfg);
        let hwnd = hwnd.ok_or_else(|| format!("Fenêtre introuvable : ouvre d'abord {what}."))?;
        if is_minimized(hwnd) {
            unminimize_and_wait(hwnd);
        }
        if is_minimized(hwnd) {
            return Err(format!("{what} est réduit dans la barre des tâches et n'a pas pu être réaffiché : clique dessus, puis relance."));
        }

        // Son : un fil par source, chacun sur son port local
        self.stop_flag = Arc::new(AtomicBool::new(false));
        let mut audio_inputs: Vec<(u16, u32)> = Vec::new();
        for (enabled, src) in [(cfg.audio_pc, AudioSource::PcSound), (cfg.audio_mic, AudioSource::Mic)] {
            if !enabled {
                continue;
            }
            let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("Port local indisponible : {e}"))?;
            let port = listener.local_addr().map_err(|e| e.to_string())?.port();
            let (tx, rx) = mpsc::channel();
            spawn_audio_feeder(src, listener, self.stop_flag.clone(), tx);
            let rate = rx.recv_timeout(Duration::from_secs(4)).unwrap_or(48_000);
            audio_inputs.push((port, rate));
        }

        let (crop, crop_msg) = effective_crop(&ffmpeg, hwnd, cfg);
        if let Ok(mut sh) = self.shared.lock() {
            sh.auto_crop = (!crop_msg.is_empty() && crop_msg.starts_with('🎯')).then_some(crop);
            sh.auto_crop_status = crop_msg;
        }
        let (w, h) = output_size(cfg);
        let fps = cfg.fps;
        let mut graph = format!(
            "{src},hwdownload,format=bgra,scale={w}:{h}:force_original_aspect_ratio=decrease:force_divisible_by=2:flags=bicubic,\
             pad={w}:{h}:(ow-iw)/2:(oh-ih)/2:color=black,setsar=1,fps={fps},format=nv12[v];",
            src = gfxcapture_source(hwnd, fps, crop)
        );
        match audio_inputs.len() {
            0 => graph.push_str("anullsrc=r=48000:cl=stereo[a]"),
            1 => graph.push_str("[0:a]aresample=48000:async=1000[a]"),
            n => {
                for i in 0..n {
                    graph.push_str(&format!("[{i}:a]"));
                }
                graph.push_str(&format!("amix=inputs={n}:duration=longest:normalize=0,aresample=48000:async=1000[a]"));
            }
        }

        // Pas de -nostdin : l'arrêt propre envoie « q » sur l'entrée standard de FFmpeg
        let mut args: Vec<String> =
            ["-hide_banner", "-loglevel", "warning", "-stats"].iter().map(|s| s.to_string()).collect();
        for (port, rate) in &audio_inputs {
            args.extend(
                [
                    "-thread_queue_size",
                    "1024",
                    "-f",
                    "f32le",
                    "-ar",
                    &rate.to_string(),
                    "-ac",
                    "2",
                    "-i",
                    &format!("tcp://127.0.0.1:{port}"),
                ]
                .iter()
                .map(|s| s.to_string()),
            );
        }
        args.extend(["-filter_complex".to_string(), graph, "-map".into(), "[v]".into(), "-map".into(), "[a]".into()]);
        args.extend(encoder_args(cfg));
        args.extend(
            ["-c:a", "aac", "-b:a", &format!("{}k", effective_bitrates(cfg).1), "-ar", "48000", "-ac", "2"]
                .iter()
                .map(|s| s.to_string()),
        );
        if dests.len() == 1 {
            args.extend(["-f".into(), "flv".into(), "-flvflags".into(), "no_duration_filesize".into(), dests[0].1.clone()]);
        } else {
            // Plusieurs plateformes : une seule image encodée, envoyée à chacune ; si l'une échoue
            // (clé refusée, coupure), les autres continuent
            let tee = dests
                .iter()
                .map(|d| format!("[f=flv:onfail=ignore:flvflags=no_duration_filesize]{}", d.1))
                .collect::<Vec<_>>()
                .join("|");
            args.extend(["-flags".into(), "+global_header".into(), "-f".into(), "tee".into(), tee]);
        }

        let secrets: Vec<String> = dests.iter().map(|d| d.2.clone()).collect();
        let mut child = Command::new(&ffmpeg)
            .args(&args)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                self.stop_flag.store(true, Ordering::Relaxed);
                format!("Impossible de lancer FFmpeg : {e}")
            })?;

        // Lecture du journal de FFmpeg (statistiques et erreurs), clés masquées
        if let Some(mut err) = child.stderr.take() {
            let shared = self.shared.clone();
            if let Ok(mut sh) = shared.lock() {
                sh.stats.clear();
                sh.log.clear();
                sh.got_frames = false;
            }
            thread::spawn(move || {
                let mut buf = [0u8; 4096];
                let mut line: Vec<u8> = Vec::new();
                while let Ok(n) = err.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    for &b in &buf[..n] {
                        if b == b'\r' || b == b'\n' {
                            if !line.is_empty() {
                                let text = mask(String::from_utf8_lossy(&line).trim(), &secrets);
                                if let Ok(mut sh) = shared.lock() {
                                    if text.starts_with("frame=") {
                                        sh.got_frames = !text.starts_with("frame=    0");
                                        sh.stats = text;
                                    } else {
                                        sh.log.push_back(text);
                                        while sh.log.len() > 40 {
                                            sh.log.pop_front();
                                        }
                                    }
                                }
                                line.clear();
                            }
                        } else {
                            line.push(b);
                        }
                    }
                }
            });
        }

        self.destinations_label = dests.iter().map(|d| d.0.clone()).collect::<Vec<_>>().join(" + ");
        self.child = Some(child);
        self.started = Some(Instant::now());
        self.status = EngineStatus::Starting;
        self.capture_hwnd = Some(hwnd);
        self.window_restored_count = 0;
        Ok(())
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
        if let Some(mut child) = self.child.take() {
            if let Some(stdin) = child.stdin.as_mut() {
                let _ = stdin.write_all(b"q");
                let _ = stdin.flush();
            }
            let deadline = Instant::now() + Duration::from_secs(4);
            loop {
                match child.try_wait() {
                    Ok(Some(_)) => break,
                    _ if Instant::now() > deadline => {
                        let _ = child.kill();
                        let _ = child.wait();
                        break;
                    }
                    _ => thread::sleep(Duration::from_millis(50)),
                }
            }
        }
        self.started = None;
        self.capture_hwnd = None;
        self.status = EngineStatus::Idle;
    }

    /// À appeler à chaque image de la régie : suit l'état de FFmpeg et garde la fenêtre capturée affichée
    pub fn tick(&mut self) {
        let Some(child) = self.child.as_mut() else { return };
        if let Ok(Some(code)) = child.try_wait() {
            self.stop_flag.store(true, Ordering::Relaxed);
            self.child = None;
            self.started = None;
            self.capture_hwnd = None;
            let last = self
                .shared
                .lock()
                .map(|sh| {
                    sh.log
                        .iter()
                        .rev()
                        .find(|l| !l.trim().is_empty())
                        .cloned()
                        .unwrap_or_default()
                })
                .unwrap_or_default();
            self.status = EngineStatus::Failed(if last.is_empty() {
                format!("FFmpeg s'est arrêté (code {:?}).", code.code())
            } else {
                last
            });
            return;
        }
        if self.status == EngineStatus::Starting && self.shared.lock().map(|s| s.got_frames).unwrap_or(false) {
            self.status = EngineStatus::Live;
        }
        if self.last_window_check.elapsed() > Duration::from_secs(1) {
            self.last_window_check = Instant::now();
            if let Some(h) = self.capture_hwnd {
                if is_minimized(h) {
                    unminimize(h);
                    self.window_restored_count += 1;
                }
            }
        }
    }
}

/// Capture une seule image de la fenêtre choisie (avec le recadrage) dans stream_apercu.png, en arrière-plan
pub fn capture_preview(cfg: &StreamConfig, shared: Arc<Mutex<EngineShared>>) {
    let sh2 = shared.clone();
    let set = move |msg: &str, done: bool| {
        if let Ok(mut sh) = sh2.lock() {
            sh.preview_status = msg.to_string();
            if done {
                sh.preview_version += 1;
            }
        }
    };
    let Some(ffmpeg) = resolve_ffmpeg(cfg) else {
        set("❌ FFmpeg introuvable.", false);
        return;
    };
    let (hwnd, what) = capture_target(cfg);
    let Some(hwnd) = hwnd else {
        set(&format!("❌ Fenêtre introuvable : ouvre d'abord {what}."), false);
        return;
    };
    let hwnd_val = hwnd.0 as usize;
    set("⏳ Capture en cours…", false);
    let cfg = cfg.clone();
    let out = app_path(PREVIEW_FILE);
    thread::spawn(move || {
        let hwnd = HWND(hwnd_val as *mut _);
        if is_minimized(hwnd) {
            unminimize_and_wait(hwnd);
        }
        let (crop, crop_msg) = effective_crop(&ffmpeg, hwnd, &cfg);
        if let Ok(mut sh) = shared.lock() {
            sh.auto_crop = crop_msg.starts_with('🎯').then_some(crop);
            sh.auto_crop_status = crop_msg;
        }
        let source = gfxcapture_source(hwnd, cfg.fps, crop);
        let _ = std::fs::remove_file(&out);
        let child = Command::new(&ffmpeg)
            .args(["-hide_banner", "-loglevel", "error", "-y", "-filter_complex"])
            .arg(format!("{source},hwdownload,format=bgra"))
            .args(["-frames:v", "1", "-update", "1"])
            .arg(&out)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        let ok = match child {
            Ok(mut c) => {
                let deadline = Instant::now() + Duration::from_secs(8);
                loop {
                    match c.try_wait() {
                        Ok(Some(st)) => break st.success(),
                        _ if Instant::now() > deadline => {
                            let _ = c.kill();
                            break false;
                        }
                        _ => thread::sleep(Duration::from_millis(50)),
                    }
                }
            }
            Err(_) => false,
        };
        if ok && out.is_file() {
            set("✅ Aperçu à jour", true);
        } else {
            set("❌ Pas d'image reçue : la fenêtre est peut-être réduite ou fermée.", false);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stream_config::{Platform, StreamDestination};

    /// Essai sur la vraie fenêtre de TikTok LIVE Studio :
    /// `cargo test --release --bin Telecommande_Live_Rust recadrage_reel -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn recadrage_reel() {
        let ffmpeg = detect_ffmpeg().expect("ffmpeg");
        let hwnd = tiktok_studio_window().expect("TikTok LIVE Studio n'est pas ouvert");
        let t = Instant::now();
        let cfg = StreamConfig::default();
        println!("{:?} en {:?}", effective_crop(&ffmpeg, hwnd, &cfg), t.elapsed());
    }

    /// Test manuel : `cargo test --release live_local -- --ignored --nocapture`
    /// Un FFmpeg local joue le rôle de YouTube et enregistre ce qu'il reçoit (variable STREAM_TEST_OUT).
    #[test]
    #[ignore]
    fn live_local() {
        let out = std::env::var("STREAM_TEST_OUT").expect("STREAM_TEST_OUT");
        let ffmpeg = detect_ffmpeg().expect("ffmpeg");
        let mut server = Command::new(&ffmpeg)
            .args(["-hide_banner", "-loglevel", "error", "-y", "-listen", "1", "-i", "rtmp://127.0.0.1:19350/live2/cle-de-test", "-c", "copy", &out])
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        thread::sleep(Duration::from_millis(1500));
        let mut cfg = StreamConfig::default();
        cfg.capture_source = std::env::var("STREAM_TEST_SOURCE").unwrap_or_else(|_| "tiktok_studio".into());
        cfg.destinations.push(StreamDestination {
            enabled: true,
            platform: Platform::YouTube,
            name: "YouTube".into(),
            server_url: "rtmp://127.0.0.1:19350/live2".into(),
            stream_key: "cle-de-test".into(),
            remembered: Vec::new(),
        });
        let mut engine = StreamEngine::default();
        engine.start(&cfg).expect("start");
        for _ in 0..80 {
            thread::sleep(Duration::from_millis(100));
            engine.tick();
        }
        let sh = engine.shared.lock().unwrap();
        println!("STATUS live={} stats={}", engine.status == EngineStatus::Live, sh.stats);
        for l in &sh.log {
            println!("LOG {l}");
        }
        drop(sh);
        engine.stop();
        let _ = server.wait();
    }

    fn dest(p: Platform, server: &str, key: &str, enabled: bool) -> StreamDestination {
        StreamDestination {
            enabled,
            platform: p,
            name: format!("{p:?}"),
            server_url: server.into(),
            stream_key: key.into(),
            remembered: Vec::new(),
        }
    }

    #[test]
    fn plusieurs_plateformes_et_debits() {
        let mut cfg = StreamConfig::default();
        cfg.video_kbps = 9000;
        cfg.audio_kbps = 320;
        cfg.destinations.push(dest(Platform::YouTube, "rtmp://a.rtmp.youtube.com/live2", "yt", true));
        cfg.destinations.push(dest(Platform::Kick, "rtmps://exemple.live-video.net/app/", "kk", true));
        cfg.destinations.push(dest(Platform::Facebook, "rtmps://live-api-s.facebook.com:443/rtmp/", "fb", false));
        cfg.destinations.push(dest(Platform::Twitch, "rtmp://live.twitch.tv/app", "", true)); // clé manquante
        let d = live_destinations(&cfg);
        assert_eq!(d.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["YouTube", "Kick"]);
        assert_eq!(d[1].1, "rtmps://exemple.live-video.net/app/kk");
        // Kick : 8 000 kbit/s au plus
        let (v, a, why) = effective_bitrates(&cfg);
        assert_eq!((v, a), (8000, 320));
        assert!(why.unwrap().contains("Kick"));
        // Avec Facebook cochée : son 256 au plus
        cfg.destinations[2].enabled = true;
        assert_eq!(effective_bitrates(&cfg).1, 256);
        // YouTube seule : rien n'est baissé
        for d in cfg.destinations.iter_mut().skip(1) {
            d.enabled = false;
        }
        assert_eq!(effective_bitrates(&cfg), (9000, 320, None));
        // Image clé forcée toutes les 2 s et profil High
        let args = encoder_args(&cfg).join(" ");
        assert!(args.contains("-force_key_frames expr:gte(t,n_forced*2)") && args.contains("-profile:v high"));
    }

    /// Essai réel de multistream, sur ce PC seulement : deux FFmpeg locaux jouent YouTube et Kick.
    /// STREAM_TEST_DIR=dossier ; capture la scène 16:9 de la régie (ouverte), sans son.
    /// `cargo test --release --bin Telecommande_Live_Rust multistream_local -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn multistream_local() {
        let dir = std::env::var("STREAM_TEST_DIR").expect("STREAM_TEST_DIR");
        let ffmpeg = detect_ffmpeg().expect("ffmpeg");
        let mut servers = Vec::new();
        for (port, file) in [(19350, "youtube.flv"), (19351, "kick.flv")] {
            servers.push(
                Command::new(&ffmpeg)
                    .args(["-hide_banner", "-loglevel", "error", "-y", "-listen", "1", "-i"])
                    .arg(format!("rtmp://127.0.0.1:{port}/app/cle-{port}"))
                    .args(["-c", "copy"])
                    .arg(format!("{dir}\\{file}"))
                    .stdin(Stdio::piped())
                    .spawn()
                    .unwrap(),
            );
        }
        thread::sleep(Duration::from_millis(1500));
        let mut cfg = StreamConfig::default();
        cfg.capture_source = "scene_16_9".into();
        cfg.audio_mic = false;
        cfg.audio_pc = false;
        cfg.video_kbps = 9000;
        cfg.destinations.push(dest(Platform::YouTube, "rtmp://127.0.0.1:19350/app", "cle-19350", true));
        cfg.destinations.push(dest(Platform::Kick, "rtmp://127.0.0.1:19351/app/", "cle-19351", true));
        let mut engine = StreamEngine::default();
        engine.start(&cfg).expect("start");
        for _ in 0..90 {
            thread::sleep(Duration::from_millis(100));
            engine.tick();
        }
        let sh = engine.shared.lock().unwrap();
        println!("STATUS live={} stats={}", engine.status == EngineStatus::Live, sh.stats);
        for l in &sh.log {
            println!("LOG {l}");
        }
        drop(sh);
        engine.stop();
        for mut s in servers {
            let _ = s.wait();
        }
    }
}
