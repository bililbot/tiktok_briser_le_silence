//! 2.20.0 : sources du son du Stream, programme par programme.
//!
//! - `active_apps()` : programmes qui ont une session de son sur la sortie par défaut, regroupés par programme
//!   (Spotify, Chrome, TikTok LIVE Studio…), avec leur niveau ; les scènes de la régie (Edge lancé par la régie)
//!   forment le groupe « regie ».
//! - `spawn_mixer` : capte chaque programme coché (Windows 10 2004+, « process loopback », arbre de processus
//!   inclus) et le micro, tous convertis par Windows en 48 kHz stéréo flottant, applique le volume de chacun et
//!   fabrique un ou deux sons : complet, et « sans musique » (sans les sources marquées 🎵). Chaque son part vers
//!   FFmpeg par une connexion TCP locale. Les réglages (cases, volumes) s'appliquent en direct.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use windows::core::{implement, Interface, HRESULT};
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{
    eCapture, eConsole, eRender, ActivateAudioInterfaceAsync, IActivateAudioInterfaceAsyncOperation,
    IActivateAudioInterfaceCompletionHandler, IActivateAudioInterfaceCompletionHandler_Impl, IAudioCaptureClient,
    IAudioClient, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, MMDeviceEnumerator,
    AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK,
    AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, AUDIOCLIENT_ACTIVATION_PARAMS, AUDIOCLIENT_ACTIVATION_PARAMS_0,
    AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK, AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS,
    PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE, VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, WAVEFORMATEX,
};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, IAgileObject, IAgileObject_Impl, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject};

pub const RATE: u32 = 48_000;
/// Groupe des scènes et sons de la régie elle-même
pub const REGIE_KEY: &str = "regie";

/// Une source du son, retenue dans stream_config.json
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SoundSource {
    /// Nom du programme en minuscules (« spotify.exe ») ou « regie »
    pub key: String,
    pub label: String,
    /// Envoyé dans le Stream
    pub send: bool,
    /// Volume en % (0 à 200)
    pub volume: u32,
    /// 🎵 Musique : retiré du son « sans musique »
    pub music: bool,
}

impl Default for SoundSource {
    fn default() -> Self {
        Self { key: String::new(), label: String::new(), send: true, volume: 100, music: false }
    }
}

const MUSIC_APPS: &[&str] = &[
    "spotify.exe", "chrome.exe", "msedge.exe", "firefox.exe", "brave.exe", "opera.exe", "opera_gx.exe", "vlc.exe",
    "deezer.exe", "applemusic.exe", "itunes.exe", "music.ui.exe", "tidal.exe", "amazon music.exe", "foobar2000.exe",
    "aimp.exe", "winamp.exe", "musicbee.exe", "youtube music.exe", "wmplayer.exe", "media player.exe",
];

impl SoundSource {
    /// Réglages d'office d'un programme vu pour la première fois
    pub fn new_for(key: &str) -> Self {
        Self { key: key.to_string(), label: app_label(key), send: true, volume: 100, music: MUSIC_APPS.contains(&key) }
    }
}

/// Nom lisible d'un programme
pub fn app_label(key: &str) -> String {
    match key {
        REGIE_KEY => "Régie (scènes, vidéos, jingles)".into(),
        "spotify.exe" => "Spotify".into(),
        "chrome.exe" => "Google Chrome".into(),
        "msedge.exe" => "Microsoft Edge".into(),
        "firefox.exe" => "Firefox".into(),
        "discord.exe" => "Discord".into(),
        "vlc.exe" => "VLC".into(),
        k if k.starts_with("tiktok live studio") => "TikTok LIVE Studio".into(),
        k => {
            let base = k.strip_suffix(".exe").unwrap_or(k);
            let mut c = base.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
    }
}

/// Réglages lus en direct par le mélangeur
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MixSettings {
    pub apps_on: bool,
    pub mic_on: bool,
    pub mic_volume: u32,
    pub sources: Vec<SoundSource>,
    /// 2.21.0 : baisser les sources 🎵 quand le micro capte la voix
    pub duck_on: bool,
    /// Volume restant de la musique pendant la parole, en %
    pub duck_level: u32,
    /// Niveau du micro (crête, en %) à partir duquel on considère que tu parles
    pub duck_threshold: u32,
}

/// Niveau du micro vu par le mélangeur (crête × 1000) et musique baissée ou non, pour la régie
pub static MIC_LEVEL: AtomicU32 = AtomicU32::new(0);
pub static DUCKING: AtomicBool = AtomicBool::new(false);

/// Baisse la musique en douceur dès que la voix arrive, et la remonte quand elle s'arrête
struct Ducker {
    gain: f32,
    hold: f32,
}

impl Ducker {
    const HOLD: f32 = 0.8;
    const DOWN: f32 = 0.08;
    const UP: f32 = 0.7;

    /// `peak` : crête du micro pendant les `dt` dernières secondes. Renvoie le volume de la musique à la fin
    fn step(&mut self, s: &MixSettings, peak: f32, dt: f32) -> f32 {
        let on = s.duck_on && s.mic_on;
        if on && peak >= s.duck_threshold.max(1) as f32 / 100.0 {
            self.hold = Self::HOLD;
        } else {
            self.hold = (self.hold - dt).max(0.0);
        }
        let low = (s.duck_level as f32 / 100.0).min(1.0);
        let (target, time) = if on && self.hold > 0.0 { (low, Self::DOWN) } else { (1.0, Self::UP) };
        self.gain += (target - self.gain) * (1.0 - (-dt / time).exp());
        self.gain
    }
}

// ───────────────────────────── Processus ─────────────────────────────

/// Processus de Windows au-dessus des programmes (on s'arrête en dessous)
const SHELLS: &[&str] = &[
    "explorer.exe", "svchost.exe", "services.exe", "wininit.exe", "winlogon.exe", "cmd.exe", "powershell.exe",
    "pwsh.exe", "windowsterminal.exe", "conhost.exe", "openconsole.exe", "sihost.exe", "runtimebroker.exe",
    "userinit.exe", "taskhostw.exe", "rundll32.exe", "dllhost.exe", "applicationframehost.exe",
];
/// Sessions de son de Windows lui-même
const IGNORED: &[&str] = &["audiodg.exe", "svchost.exe", "explorer.exe", "shellexperiencehost.exe"];

struct Procs {
    /// pid → (pid parent, nom du programme en minuscules)
    map: HashMap<u32, (u32, String)>,
    regie: u32,
}

impl Procs {
    fn snapshot() -> Self {
        let mut map = HashMap::new();
        unsafe {
            if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
                let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
                let mut ok = Process32FirstW(snap, &mut e).is_ok();
                while ok {
                    let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                    let name = String::from_utf16_lossy(&e.szExeFile[..len]).to_lowercase();
                    map.insert(e.th32ProcessID, (e.th32ParentProcessID, name));
                    ok = Process32NextW(snap, &mut e).is_ok();
                }
                let _ = CloseHandle(snap);
            }
        }
        Self { map, regie: std::process::id() }
    }

    fn exe(&self, pid: u32) -> Option<&str> {
        self.map.get(&pid).map(|(_, n)| n.as_str())
    }

    fn parent(&self, pid: u32) -> Option<u32> {
        let (pp, _) = self.map.get(&pid)?;
        (*pp != pid && *pp != 0 && self.map.contains_key(pp)).then_some(*pp)
    }

    fn in_regie_tree(&self, pid: u32) -> bool {
        let mut cur = pid;
        for _ in 0..32 {
            if cur == self.regie {
                return true;
            }
            match self.parent(cur) {
                Some(p) => cur = p,
                None => return false,
            }
        }
        false
    }

    /// Processus « racine » : on remonte les parents jusqu'au bureau de Windows (explorer…), pour rattacher
    /// les processus annexes à leur programme (le serveur de son de TikTok LIVE Studio, l'onglet audio de Chrome)
    fn root(&self, pid: u32) -> u32 {
        let mut cur = pid;
        for _ in 0..32 {
            match self.parent(cur) {
                Some(p) if p != self.regie && self.exe(p).is_some_and(|e| !SHELLS.contains(&e)) => cur = p,
                _ => break,
            }
        }
        cur
    }

    /// Groupe d'un processus qui fait du son
    fn group_of(&self, pid: u32) -> Option<String> {
        if self.in_regie_tree(pid) {
            return Some(REGIE_KEY.into());
        }
        let exe = self.exe(self.root(pid))?;
        (!IGNORED.contains(&exe)).then(|| exe.to_string())
    }

    /// Processus à capter pour un groupe : la régie, ou chaque processus racine de ce programme
    /// (Windows capte aussi tous ses sous-processus), hors arbre de la régie
    fn roots(&self, key: &str) -> Vec<u32> {
        if key == REGIE_KEY {
            return vec![self.regie];
        }
        self.map
            .iter()
            .filter(|(&pid, (_, name))| name == key && self.root(pid) == pid && !self.in_regie_tree(pid))
            .map(|(&pid, _)| pid)
            .collect()
    }
}

// ───────────────────────────── Programmes qui font du son ─────────────────────────────

#[derive(Clone, Debug)]
pub struct ActiveApp {
    pub key: String,
    /// Niveau actuel, de 0 à 1
    pub peak: f32,
}

unsafe fn list_sessions() -> windows::core::Result<Vec<ActiveApp>> {
    let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
    let mgr: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
    let list = mgr.GetSessionEnumerator()?;
    let procs = Procs::snapshot();
    let mut by_key: Vec<ActiveApp> = Vec::new();
    for i in 0..list.GetCount()? {
        let Ok(ctrl) = list.GetSession(i) else { continue };
        let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else { continue };
        if ctrl2.IsSystemSoundsSession() == HRESULT(0) {
            continue;
        }
        let Ok(pid) = ctrl2.GetProcessId() else { continue };
        if pid == 0 {
            continue;
        }
        let Some(key) = procs.group_of(pid) else { continue };
        let peak = ctrl.cast::<IAudioMeterInformation>().and_then(|m| m.GetPeakValue()).unwrap_or(0.0);
        match by_key.iter_mut().find(|a| a.key == key) {
            Some(a) => a.peak = a.peak.max(peak),
            None => by_key.push(ActiveApp { key, peak }),
        }
    }
    Ok(by_key)
}

static ACTIVE: OnceLock<Arc<Mutex<Vec<ActiveApp>>>> = OnceLock::new();

/// Programmes qui font du son en ce moment (mis à jour 3 fois par seconde par un fil, lancé au premier appel)
pub fn active_apps() -> Vec<ActiveApp> {
    let shared = ACTIVE.get_or_init(|| {
        let s = Arc::new(Mutex::new(Vec::new()));
        let s2 = s.clone();
        thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            loop {
                let found = unsafe { list_sessions() }.unwrap_or_default();
                if let Ok(mut v) = s2.lock() {
                    *v = found;
                }
                thread::sleep(Duration::from_millis(330));
            }
        });
        s
    });
    shared.lock().map(|v| v.clone()).unwrap_or_default()
}

// ───────────────────────────── Capture ─────────────────────────────

fn float_format() -> WAVEFORMATEX {
    WAVEFORMATEX {
        wFormatTag: 3, // IEEE float
        nChannels: 2,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * 8,
        nBlockAlign: 8,
        wBitsPerSample: 32,
        cbSize: 0,
    }
}

#[implement(IActivateAudioInterfaceCompletionHandler, IAgileObject)]
struct ActivationDone(isize);

impl IActivateAudioInterfaceCompletionHandler_Impl for ActivationDone_Impl {
    fn ActivateCompleted(&self, _op: Option<&IActivateAudioInterfaceAsyncOperation>) -> windows::core::Result<()> {
        unsafe {
            let _ = SetEvent(HANDLE(self.0 as _));
        }
        Ok(())
    }
}

impl IAgileObject_Impl for ActivationDone_Impl {}

/// PROPVARIANT de type VT_BLOB (disposition mémoire de Windows en 64 bits)
#[repr(C)]
struct BlobVariant {
    vt: u16,
    r1: u16,
    r2: u16,
    r3: u16,
    cb: u32,
    pad: u32,
    data: *const u8,
}

struct Capture {
    client: IAudioClient,
    capture: IAudioCaptureClient,
}

impl Drop for Capture {
    fn drop(&mut self) {
        unsafe {
            let _ = self.client.Stop();
        }
    }
}

unsafe fn start_client(client: IAudioClient, loopback: bool) -> windows::core::Result<Capture> {
    let fmt = float_format();
    let mut flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    if loopback {
        flags |= AUDCLNT_STREAMFLAGS_LOOPBACK;
    }
    client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 2_000_000, 0, &fmt, None)?;
    let capture: IAudioCaptureClient = client.GetService()?;
    client.Start()?;
    Ok(Capture { client, capture })
}

/// Son d'un programme et de tous ses sous-processus
unsafe fn open_process(pid: u32) -> windows::core::Result<Capture> {
    let params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };
    let var = BlobVariant {
        vt: 65, // VT_BLOB
        r1: 0,
        r2: 0,
        r3: 0,
        cb: std::mem::size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32,
        pad: 0,
        data: &params as *const _ as *const u8,
    };
    let event = CreateEventW(None, false, false, None)?;
    let handler: IActivateAudioInterfaceCompletionHandler = ActivationDone(event.0 as isize).into();
    let op = ActivateAudioInterfaceAsync(
        VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
        &IAudioClient::IID,
        Some(&var as *const BlobVariant as *const _),
        &handler,
    );
    let op = match op {
        Ok(op) => op,
        Err(e) => {
            let _ = CloseHandle(event);
            return Err(e);
        }
    };
    let waited = WaitForSingleObject(event, 5000);
    let _ = CloseHandle(event);
    if waited != WAIT_OBJECT_0 {
        return Err(windows::core::Error::from_hresult(HRESULT(0x8000000Au32 as i32)));
    }
    let mut hr = HRESULT(0);
    let mut unk = None;
    op.GetActivateResult(&mut hr, &mut unk)?;
    hr.ok()?;
    let client: IAudioClient = unk.ok_or_else(|| windows::core::Error::from_hresult(HRESULT(0x80004003u32 as i32)))?.cast()?;
    start_client(client, true)
}

/// Micro par défaut
unsafe fn open_mic() -> windows::core::Result<Capture> {
    let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let device = enumerator.GetDefaultAudioEndpoint(eCapture, eConsole)?;
    let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
    start_client(client, false)
}

/// Ajoute à `out` tout ce que Windows a capté (stéréo flottante entrelacée)
unsafe fn drain(c: &Capture, out: &mut VecDeque<f32>) -> windows::core::Result<()> {
    loop {
        if c.capture.GetNextPacketSize()? == 0 {
            return Ok(());
        }
        let mut data: *mut u8 = std::ptr::null_mut();
        let mut frames: u32 = 0;
        let mut flags: u32 = 0;
        c.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
        let n = frames as usize * 2;
        if flags & 0x2 != 0 || data.is_null() {
            out.extend(std::iter::repeat(0.0).take(n));
        } else {
            out.extend(std::slice::from_raw_parts(data as *const f32, n).iter().copied());
        }
        c.capture.ReleaseBuffer(frames)?;
    }
}

// ───────────────────────────── Mélangeur ─────────────────────────────

/// Un son envoyé à FFmpeg
pub struct MixOutput {
    pub listener: TcpListener,
    /// Vrai : sans les sources marquées 🎵
    pub no_music: bool,
}

struct Live {
    key: String,
    pid: u32,
    cap: Capture,
    queue: VecDeque<f32>,
}

/// Retard volontaire : chaque source garde ~80 ms d'avance, pour absorber les paquets irréguliers
const LATENCY: f64 = 0.08;
/// Au-delà (source dont l'horloge va plus vite), le surplus le plus ancien est jeté
const MAX_QUEUE_SECS: f64 = 0.35;

pub fn spawn_mixer(settings: Arc<Mutex<MixSettings>>, outputs: Vec<MixOutput>, stop: Arc<AtomicBool>) {
    thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        // Attente de la connexion de FFmpeg à chaque son
        let mut streams: Vec<(TcpStream, bool)> = Vec::new();
        let wait_start = Instant::now();
        for o in &outputs {
            let _ = o.listener.set_nonblocking(true);
        }
        while streams.len() < outputs.len() {
            if stop.load(Ordering::Relaxed) || wait_start.elapsed() > Duration::from_secs(20) {
                return;
            }
            let o = &outputs[streams.len()];
            match o.listener.accept() {
                Ok((s, _)) => {
                    let _ = s.set_nonblocking(false);
                    let _ = s.set_nodelay(true);
                    streams.push((s, o.no_music));
                }
                Err(_) => thread::sleep(Duration::from_millis(20)),
            }
        }

        let mut lives: Vec<Live> = Vec::new();
        let mut mic: Option<(Capture, VecDeque<f32>)> = None;
        let mut failed: HashMap<(String, u32), Instant> = HashMap::new();
        let mut last_scan = Instant::now() - Duration::from_secs(10);
        let mut last_mic_try = Instant::now() - Duration::from_secs(10);
        let rate = RATE as f64;
        let start = Instant::now();
        let mut written: u64 = 0;
        let mut cur = settings.lock().map(|s| s.clone()).unwrap_or_default();
        let mut bytes: Vec<u8> = Vec::new();
        let mut ducker = Ducker { gain: 1.0, hold: 0.0 };

        while !stop.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(10));
            if let Ok(s) = settings.lock() {
                if *s != cur {
                    cur = s.clone();
                }
            }

            // Toutes les 2 s : ouvrir les programmes cochés (et leurs nouveaux processus), fermer les autres
            if last_scan.elapsed() > Duration::from_secs(2) {
                last_scan = Instant::now();
                let procs = Procs::snapshot();
                let wanted: Vec<(String, u32)> = if cur.apps_on {
                    cur.sources
                        .iter()
                        .filter(|s| s.send)
                        .flat_map(|s| procs.roots(&s.key).into_iter().map(move |p| (s.key.clone(), p)))
                        .collect()
                } else {
                    Vec::new()
                };
                lives.retain(|l| wanted.iter().any(|(k, p)| *k == l.key && *p == l.pid));
                for (key, pid) in wanted {
                    if lives.iter().any(|l| l.key == key && l.pid == pid) {
                        continue;
                    }
                    if failed.get(&(key.clone(), pid)).is_some_and(|t| t.elapsed() < Duration::from_secs(30)) {
                        continue;
                    }
                    match unsafe { open_process(pid) } {
                        Ok(cap) => lives.push(Live { key, pid, cap, queue: VecDeque::new() }),
                        Err(_) => {
                            failed.insert((key, pid), Instant::now());
                        }
                    }
                }
            }
            if cur.mic_on && mic.is_none() && last_mic_try.elapsed() > Duration::from_secs(5) {
                last_mic_try = Instant::now();
                mic = unsafe { open_mic() }.ok().map(|c| (c, VecDeque::new()));
            }
            if !cur.mic_on {
                mic = None;
            }

            // Lecture de tout ce qui a été capté
            lives.retain_mut(|l| unsafe { drain(&l.cap, &mut l.queue) }.is_ok());
            if let Some((c, q)) = mic.as_mut() {
                if unsafe { drain(c, q) }.is_err() {
                    mic = None;
                }
            }
            let max_q = (rate * MAX_QUEUE_SECS) as usize * 2;
            for q in lives.iter_mut().map(|l| &mut l.queue).chain(mic.as_mut().map(|m| &mut m.1)) {
                if q.len() > max_q {
                    let extra = q.len() - max_q;
                    q.drain(..extra);
                }
            }

            // Combien d'images de son produire, d'après l'horloge
            let expected = (start.elapsed().as_secs_f64() - LATENCY).max(0.0) * rate;
            if expected <= written as f64 + 1.0 {
                continue;
            }
            let n = (expected as u64 - written) as usize;
            let mut mixes: Vec<Vec<f32>> = streams.iter().map(|_| vec![0.0f32; n * 2]).collect();
            let vol_of = |key: &str| -> (f32, bool) {
                cur.sources
                    .iter()
                    .find(|s| s.key == key)
                    .map(|s| (if s.send { s.volume as f32 / 100.0 } else { 0.0 }, s.music))
                    .unwrap_or((0.0, false))
            };
            // Musique baissée pendant la parole : la voix est repérée sur tout ce que le micro a en file
            // (~80 ms d'avance), donc la musique descend déjà quand le premier mot sort
            let mic_peak = mic.as_ref().map(|(_, q)| q.iter().fold(0.0f32, |a, v| a.max(v.abs()))).unwrap_or(0.0);
            let g0 = ducker.gain;
            let g1 = ducker.step(&cur, mic_peak, n as f32 / RATE as f32);
            MIC_LEVEL.store((mic_peak * 1000.0) as u32, Ordering::Relaxed);
            DUCKING.store(ducker.hold > 0.0, Ordering::Relaxed);
            let mut add = |q: &mut VecDeque<f32>, vol: f32, music: bool| {
                let take = q.len().min(n * 2);
                for (i, v) in q.drain(..take).enumerate() {
                    let vol = if music { vol * (g0 + (g1 - g0) * (i / 2) as f32 / n as f32) } else { vol };
                    for (m, (_, no_music)) in mixes.iter_mut().zip(streams.iter()) {
                        if !(music && *no_music) {
                            m[i] += v * vol;
                        }
                    }
                }
            };
            for l in lives.iter_mut() {
                let (vol, music) = vol_of(&l.key);
                add(&mut l.queue, vol, music);
            }
            if let Some((_, q)) = mic.as_mut() {
                add(q, cur.mic_volume as f32 / 100.0, false);
            }
            for (m, (s, _)) in mixes.iter().zip(streams.iter_mut()) {
                bytes.clear();
                for v in m {
                    bytes.extend_from_slice(&v.clamp(-1.0, 1.0).to_le_bytes());
                }
                if s.write_all(&bytes).is_err() {
                    return; // FFmpeg s'est arrêté
                }
            }
            written += n as u64;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noms_et_reglages_d_office() {
        assert_eq!(app_label("spotify.exe"), "Spotify");
        assert_eq!(app_label("tiktok live studio.exe"), "TikTok LIVE Studio");
        assert_eq!(app_label("obs64.exe"), "Obs64");
        assert!(SoundSource::new_for("spotify.exe").music);
        assert!(!SoundSource::new_for("tiktok live studio.exe").music);
        assert!(SoundSource::new_for("discord.exe").send);
    }

    #[test]
    fn musique_baissee_pendant_la_voix() {
        let s = MixSettings { mic_on: true, duck_on: true, duck_level: 20, duck_threshold: 5, ..Default::default() };
        let mut d = Ducker { gain: 1.0, hold: 0.0 };
        let run = |d: &mut Ducker, s: &MixSettings, peak: f32, secs: f32| {
            for _ in 0..(secs * 100.0) as usize {
                d.step(s, peak, 0.01);
            }
            d.gain
        };
        assert!(run(&mut d, &s, 0.01, 1.0) > 0.99); // souffle : rien ne bouge
        assert!(run(&mut d, &s, 0.3, 0.4) < 0.22); // voix : baisse rapide
        assert!(run(&mut d, &s, 0.0, 0.5) < 0.22); // petite pause entre deux mots : reste basse
        assert!(run(&mut d, &s, 0.0, 5.0) > 0.98); // silence : remonte
        // Option décochée, ou micro coupé : volume normal
        assert!(run(&mut d, &MixSettings { duck_on: false, ..s.clone() }, 0.5, 1.0) > 0.97);
        assert!(run(&mut d, &MixSettings { mic_on: false, ..s }, 0.5, 1.0) > 0.97);
    }

    /// Capte un vrai programme : `SON_PROGRAMME=spotify.exe cargo test … son_programme_reel -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn son_programme_reel() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let key = std::env::var("SON_PROGRAMME").unwrap_or_else(|_| "spotify.exe".into());
        println!("Programmes qui font du son : {:?}", unsafe { list_sessions() }.map(|v| v.iter().map(|a| (a.key.clone(), a.peak)).collect::<Vec<_>>()));
        let procs = Procs::snapshot();
        let roots = procs.roots(&key);
        println!("Racines de {key} : {roots:?}");
        for pid in roots {
            match unsafe { open_process(pid) } {
                Ok(c) => {
                    let mut q = VecDeque::new();
                    let mut r = Ok(());
                    for _ in 0..200 {
                        thread::sleep(Duration::from_millis(10));
                        r = unsafe { drain(&c, &mut q) };
                    }
                    let peak = q.iter().fold(0.0f32, |a, v| a.max(v.abs()));
                    println!("pid {pid} : {r:?}, {} échantillons, crête {peak:.3}", q.len());
                }
                Err(e) => println!("pid {pid} : échec {e:?}"),
            }
        }
    }
}
