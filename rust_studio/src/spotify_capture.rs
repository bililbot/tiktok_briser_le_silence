//! Encart « 🎤 Paroles Spotify » (2.15.0) : la régie capture la fenêtre de Spotify (vue Paroles)
//! et l'envoie aux scènes, image par image.
//!
//! - Capture : FFmpeg et Windows Graphics Capture (`gfxcapture`), comme le stream YouTube. Ça marche
//!   quand Spotify est caché derrière d'autres fenêtres, pas quand il est réduit : la régie le réaffiche
//!   alors sans lui donner le focus.
//! - FFmpeg recadre (en % de la fenêtre), réduit à 960 px de large au plus et sort des JPEG à la suite
//!   (`-f mjpeg`, 10 images/s au plus). Windows n'envoie une image que quand l'affichage change.
//! - La dernière image est gardée en mémoire ; les scènes la demandent sur `/spotify_frame.jpg?after=N`
//!   (attente d'une image plus récente, au plus 600 ms, sinon réponse 204).
//! - La capture ne tourne que pendant que l'encart est affiché.

use std::io::Read;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;

use crate::stream_config::StreamConfig;
use crate::{FullLiveState, CREATE_NO_WINDOW};

/// Dernière image capturée : (numéro, JPEG)
static LATEST: Mutex<Option<(u64, Arc<Vec<u8>>)>> = Mutex::new(None);
static NEW_FRAME: Condvar = Condvar::new();
/// Message d'état affiché dans la régie
static STATUS: Mutex<String> = Mutex::new(String::new());
/// Capture en cours (sinon les scènes cachent l'encart : pas de paroles à montrer)
static ON_AIR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn on_air() -> bool {
    ON_AIR.load(std::sync::atomic::Ordering::Relaxed)
}

fn set_on_air(v: bool) {
    ON_AIR.store(v, std::sync::atomic::Ordering::Relaxed);
}

pub fn status() -> String {
    STATUS.lock().map(|s| s.clone()).unwrap_or_default()
}

fn set_status(s: &str) {
    if let Ok(mut st) = STATUS.lock() {
        if *st != s {
            *st = s.to_string();
        }
    }
}

/// Dernière image (pour l'aperçu de la régie)
pub fn latest() -> Option<(u64, Arc<Vec<u8>>)> {
    LATEST.lock().ok().and_then(|l| l.clone())
}

/// Image plus récente que `after`, en attendant au plus `timeout`
pub fn wait_frame(after: u64, timeout: Duration) -> Option<(u64, Arc<Vec<u8>>)> {
    let guard = LATEST.lock().ok()?;
    let (guard, _) = NEW_FRAME
        .wait_timeout_while(guard, timeout, |l| l.as_ref().map(|(seq, _)| *seq <= after).unwrap_or(true))
        .ok()?;
    guard.as_ref().filter(|(seq, _)| *seq > after).cloned()
}

fn push_frame(jpeg: Vec<u8>) {
    if let Ok(mut l) = LATEST.lock() {
        let seq = l.as_ref().map(|(s, _)| s + 1).unwrap_or(1);
        *l = Some((seq, Arc::new(jpeg)));
    }
    NEW_FRAME.notify_all();
}

/// Fenêtre principale de Spotify : fenêtre visible, assez grande, dont le programme est Spotify.exe
/// (son titre change à chaque morceau, on ne peut donc pas la chercher par son titre)
pub fn find_spotify_window() -> Option<HWND> {
    use windows::Win32::Foundation::{CloseHandle, BOOL, LPARAM, RECT};
    use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowRect, GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    };
    unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let found = &mut *(lparam.0 as *mut Option<HWND>);
        if !IsWindowVisible(hwnd).as_bool() || GetWindowTextLengthW(hwnd) == 0 {
            return BOOL(1);
        }
        let mut r = RECT::default();
        let _ = GetWindowRect(hwnd, &mut r);
        if !IsIconic(hwnd).as_bool() && (r.right - r.left < 300 || r.bottom - r.top < 200) {
            return BOOL(1);
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return BOOL(1);
        }
        let Ok(proc) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return BOOL(1) };
        let mut buf = [0u16; 520];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(proc, PROCESS_NAME_WIN32, windows::core::PWSTR(buf.as_mut_ptr()), &mut len).is_ok();
        let _ = CloseHandle(proc);
        if ok {
            let path = String::from_utf16_lossy(&buf[..len as usize]).to_lowercase();
            if path.ends_with("\\spotify.exe") {
                *found = Some(hwnd);
                return BOOL(0);
            }
        }
        BOOL(1)
    }
    let mut found: Option<HWND> = None;
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&mut found as *mut _ as isize));
    }
    found
}

fn is_minimized(hwnd: HWND) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::IsIconic;
    unsafe { IsIconic(hwnd).as_bool() }
}

// ---------------------------------------------------------------------------------------------
// 2.16.0 : cadre des paroles trouvé automatiquement
//
// Spotify (Chromium) décrit son interface à Windows (UI Automation, vue complète). Chaque ligne de paroles
// est un texte rangé dans un ou deux blocs, sous un même conteneur (la zone qui défile) : c'est le conteneur
// qui regroupe le plus de vraies lignes (8 au moins, les unes sous les autres). Le recadrage, en ‰ de la
// fenêtre, est la zone des lignes (plus une marge) réduite à ce qui est visible : le conteneur et ses
// parents rognent ce qui a défilé.
// ---------------------------------------------------------------------------------------------

/// Cadre trouvé : recadrage en ‰ (gauche, haut, droite, bas), et moment où il a été vu pour la dernière fois
static AUTO_FRAME: Mutex<Option<([u32; 4], Instant)>> = Mutex::new(None);
/// Dernier résultat de la recherche (pour l'affichage dans la régie)
static AUTO_STATUS: Mutex<String> = Mutex::new(String::new());

pub fn auto_status() -> String {
    AUTO_STATUS.lock().map(|s| s.clone()).unwrap_or_default()
}

fn set_auto_status(s: &str) {
    if let Ok(mut st) = AUTO_STATUS.lock() {
        if *st != s {
            *st = s.to_string();
        }
    }
}

fn auto_frame() -> Option<[u32; 4]> {
    AUTO_FRAME.lock().ok().and_then(|f| f.map(|(c, _)| c))
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect {
    l: i32,
    t: i32,
    r: i32,
    b: i32,
}

impl Rect {
    fn is_empty(&self) -> bool {
        self.r <= self.l || self.b <= self.t
    }
    fn intersect(&self, o: &Rect) -> Rect {
        Rect { l: self.l.max(o.l), t: self.t.max(o.t), r: self.r.min(o.r), b: self.b.min(o.b) }
    }
}

/// Nœud de l'arbre UI Automation : parent, zone visible (rognée par les parents), zone réelle,
/// longueur du texte (0 si ce n'est pas un texte)
struct Node {
    parent: Option<usize>,
    clip: Rect,
    own: Rect,
    text_len: usize,
}

/// Marge autour des paroles (px)
const LYRICS_MARGIN: i32 = 16;
/// Bordure de la fenêtre Spotify retirée quand les paroles l'occupent entière (‰)
const FULL_WINDOW_BORDER: u32 = 12;

/// Choisit les paroles et renvoie le recadrage en ‰ de `win` : la zone des lignes de paroles,
/// avec une petite marge, réduite à ce qui est visible dans leur conteneur
fn pick_lyrics_frame(nodes: &[Node], win: Rect) -> Option<([u32; 4], usize)> {
    use std::collections::{BTreeSet, HashMap};
    struct Group {
        lines: usize,
        chars: usize,
        tops: BTreeSet<i32>,
        bbox: Option<Rect>,
    }
    let mut groups: HashMap<usize, Group> = HashMap::new();
    for n in nodes.iter().filter(|n| n.text_len >= 3) {
        // Une ligne de paroles est un texte, rangé dans un ou deux blocs à elle : on compte pour les trois
        // conteneurs au-dessus, le vrai conteneur (celui qui regroupe toutes les lignes) ressort en tête
        let p1 = n.parent;
        let p2 = p1.and_then(|p| nodes[p].parent);
        let p3 = p2.and_then(|p| nodes[p].parent);
        for c in [p1, p2, p3].into_iter().flatten() {
            let g = groups.entry(c).or_insert(Group { lines: 0, chars: 0, tops: BTreeSet::new(), bbox: None });
            g.lines += 1;
            g.chars += n.text_len;
            g.tops.insert(n.own.t / 4);
            g.bbox = Some(match g.bbox {
                Some(b) => Rect { l: b.l.min(n.own.l), t: b.t.min(n.own.t), r: b.r.max(n.own.r), b: b.b.max(n.own.b) },
                None => n.own,
            });
        }
    }
    // Des paroles : au moins 8 vraies lignes, les unes sous les autres, et assez de texte
    let (best, n, bbox) = groups
        .iter()
        .filter(|(_, g)| g.lines >= 8 && g.tops.len() >= 6 && g.chars >= 120)
        .map(|(i, g)| (*i, g.lines, g.bbox))
        .max_by_key(|(i, lines, _)| (*lines, usize::MAX - *i))?;
    let n = &n;
    let bbox = bbox?;
    let m = LYRICS_MARGIN;
    let zone = Rect { l: bbox.l - m, t: bbox.t - m, r: bbox.r + m, b: bbox.b + m };
    let c = zone.intersect(&nodes[best].clip).intersect(&win);
    let (w, h) = ((win.r - win.l) as f64, (win.b - win.t) as f64);
    if w < 50.0 || h < 50.0 {
        return None;
    }
    if c.is_empty() || ((c.r - c.l) as f64) < w * 0.08 || ((c.b - c.t) as f64) < h * 0.08 {
        // Vue « paroles agrandies » de Spotify : les lignes prennent presque toute la largeur de la fenêtre,
        // mais Spotify donne des positions décalées en hauteur. Toute la fenêtre est alors occupée par les
        // paroles : on la prend entière, moins sa bordure.
        if ((bbox.r - bbox.l) as f64) >= w * 0.6 {
            return Some(([FULL_WINDOW_BORDER; 4], *n));
        }
        return None;
    }
    let pm = |v: i32, len: f64| ((v as f64 / len) * 1000.0).round().clamp(0.0, 950.0) as u32;
    Some(([pm(c.l - win.l, w), pm(c.t - win.t, h), pm(win.r - c.r, w), pm(win.b - c.b, h)], *n))
}

/// Message du bouton 🎤 de Spotify quand le morceau n'a pas de paroles (français ou anglais)
fn says_no_lyrics(name: &str) -> bool {
    let n = name.to_lowercase();
    n.contains("pas des paroles") || n.contains("pas de paroles") || n.contains("don't have the lyrics") || n.contains("don’t have the lyrics")
}

/// Résultat d'une recherche des paroles
#[derive(Debug)]
enum Found {
    /// Recadrage en ‰ et nombre de lignes
    Frame([u32; 4], usize),
    /// Spotify dit lui-même que le morceau n'a pas de paroles
    NoLyrics,
    /// Pas de paroles à l'écran
    Nothing,
}

/// Lit l'arbre UI Automation de la fenêtre Spotify et cherche le cadre des paroles
fn detect_lyrics_frame(uia: &windows::Win32::UI::Accessibility::IUIAutomation, hwnd: HWND) -> Result<Found, String> {
    use windows::Win32::UI::Accessibility::{IUIAutomationElement, UIA_ButtonControlTypeId, UIA_TextControlTypeId};
    unsafe {
        let root = uia.ElementFromHandle(hwnd).map_err(|e| e.to_string())?;
        // Vue complète : la vue simplifiée cache les blocs (cadre « Paroles », zone qui défile) dont on a besoin
        let walker = uia.RawViewWalker().map_err(|e| e.to_string())?;
        let rect_of = |e: &IUIAutomationElement| {
            e.CurrentBoundingRectangle().ok().map(|r| Rect { l: r.left, t: r.top, r: r.right, b: r.bottom })
        };
        let win = rect_of(&root).filter(|r| !r.is_empty()).ok_or("fenêtre sans taille")?;
        let mut nodes: Vec<Node> = vec![Node { parent: None, clip: win, own: win, text_len: 0 }];
        let mut stack: Vec<(IUIAutomationElement, usize)> = vec![(root, 0)];
        while let Some((el, idx)) = stack.pop() {
            if nodes.len() > 8000 {
                break;
            }
            let mut child = walker.GetFirstChildElement(&el).ok();
            while let Some(c) = child {
                let parent_clip = nodes[idx].clip;
                // Zone vide (élément caché) : on garde celle du parent pour ne pas tout perdre
                let own = rect_of(&c).filter(|r| !r.is_empty());
                let clip = match own {
                    Some(r) => r.intersect(&parent_clip),
                    None => parent_clip,
                };
                let ctype = c.CurrentControlType().ok();
                let text_len = if ctype == Some(UIA_TextControlTypeId) {
                    c.CurrentName().map(|n| n.to_string().trim().chars().count()).unwrap_or(0)
                } else {
                    0
                };
                // Bouton 🎤 de Spotify : quand le morceau n'a pas de paroles, son nom le dit
                if ctype == Some(UIA_ButtonControlTypeId) {
                    if let Ok(n) = c.CurrentName() {
                        if says_no_lyrics(&n.to_string()) {
                            return Ok(Found::NoLyrics);
                        }
                    }
                }
                // Un texte sans zone (caché) ne compte pas
                let text_len = if own.is_some() { text_len } else { 0 };
                nodes.push(Node { parent: Some(idx), clip, own: own.unwrap_or(clip), text_len });
                let next = walker.GetNextSiblingElement(&c).ok();
                // On descend aussi dans ce qui est hors de vue : les lignes de paroles qui ont défilé comptent
                stack.push((c, nodes.len() - 1));
                child = next;
            }
        }
        Ok(pick_lyrics_frame(&nodes, win).map(|(c, n)| Found::Frame(c, n)).unwrap_or(Found::Nothing))
    }
}

/// Cherche le cadre des paroles toutes les 1,5 s pendant que l'encart est affiché en mode automatique
fn spawn_frame_finder(state: Arc<Mutex<FullLiveState>>) {
    thread::spawn(move || {
        use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
        use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation};
        let uia: Option<IUIAutomation> = unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()
        };
        let Some(uia) = uia else {
            set_auto_status("❌ Windows ne permet pas de lire la fenêtre de Spotify : règle le recadrage à la main.");
            return;
        };
        loop {
            thread::sleep(Duration::from_millis(1500));
            let wanted = state.lock().map(|st| st.spotify_lyrics_visible && st.spotify_auto_frame).unwrap_or(false);
            if !wanted {
                continue;
            }
            let Some(hwnd) = find_spotify_window() else { continue };
            if is_minimized(hwnd) {
                continue;
            }
            match detect_lyrics_frame(&uia, hwnd) {
                Ok(Found::Frame(crop, lines)) => {
                    if let Ok(mut f) = AUTO_FRAME.lock() {
                        // On ne bouge le cadre que s'il a vraiment changé (sinon la capture redémarre pour rien)
                        let keep = f.map(|(old, _)| old.iter().zip(crop.iter()).all(|(a, b)| a.abs_diff(*b) <= 12)).unwrap_or(false);
                        let c = if keep { f.unwrap().0 } else { crop };
                        *f = Some((c, Instant::now()));
                    }
                    set_auto_status(&format!("🎯 Cadre des paroles trouvé ({lines} lignes)"));
                }
                Ok(Found::NoLyrics) => {
                    // Rien à montrer : la capture s'arrête et les scènes cachent l'encart
                    if let Ok(mut f) = AUTO_FRAME.lock() {
                        *f = None;
                    }
                    set_auto_status("🔇 Spotify n'a pas les paroles de ce morceau : l'encart est caché sur le live.");
                }
                Ok(Found::Nothing) => {
                    // Paroles disparues : on garde le cadre quelques secondes (changement de vue), puis on cache
                    if let Ok(mut f) = AUTO_FRAME.lock() {
                        if f.map(|(_, seen)| seen.elapsed() > Duration::from_secs(4)).unwrap_or(false) {
                            *f = None;
                        }
                    }
                    set_auto_status(
                        "⏳ Je cherche les paroles dans Spotify : affiche le bloc « Paroles » du panneau de droite, ou la vue Paroles (bouton 🎤 en bas à droite). En attendant, l'encart est caché sur le live.",
                    );
                }
                Err(e) => set_auto_status(&format!("⚠️ Lecture de la fenêtre Spotify impossible ({e}).")),
            }
        }
    });
}

/// Réglages de capture lus dans l'état du live (recadrage en ‰)
#[derive(Clone, PartialEq)]
struct Wanted {
    crop: [u32; 4],
}

/// Graphe FFmpeg : capture de la fenêtre, recadrage (en ‰ de chaque côté), réduction à 960 px de large
fn filter_graph(hwnd: HWND, crop: [u32; 4]) -> String {
    let pm = |v: u32| v.min(950) as f64 / 1000.0;
    let (mut l, mut t, mut r, mut b) = (pm(crop[0]), pm(crop[1]), pm(crop[2]), pm(crop[3]));
    // Toujours au moins 5 % de la fenêtre dans chaque sens
    if l + r > 0.95 {
        let k = 0.95 / (l + r);
        l *= k;
        r *= k;
    }
    if t + b > 0.95 {
        let k = 0.95 / (t + b);
        t *= k;
        b *= k;
    }
    let mut g = format!("gfxcapture=hwnd={}:max_framerate=10:capture_cursor=0,hwdownload,format=bgra", hwnd.0 as usize);
    if l + t + r + b > 0.0 {
        g.push_str(&format!(
            ",crop=w='iw*{:.4}':h='ih*{:.4}':x='iw*{:.4}':y='ih*{:.4}'",
            1.0 - l - r,
            1.0 - t - b,
            l,
            t
        ));
    }
    g.push_str(",scale=w='trunc(min(960,iw)/2)*2':h=-2,format=yuvj420p");
    g
}

/// Découpe le flux de FFmpeg en images JPEG (début FF D8, fin FF D9)
fn read_jpegs(mut out: impl Read) {
    let mut buf: Vec<u8> = Vec::with_capacity(512 * 1024);
    let mut chunk = [0u8; 64 * 1024];
    loop {
        let n = match out.read(&mut chunk) {
            Ok(0) | Err(_) => return,
            Ok(n) => n,
        };
        buf.extend_from_slice(&chunk[..n]);
        loop {
            let Some(start) = buf.windows(2).position(|w| w == [0xFF, 0xD8]) else {
                buf.clear();
                break;
            };
            let Some(end) = buf[start + 2..].windows(2).position(|w| w == [0xFF, 0xD9]) else {
                if start > 0 {
                    buf.drain(..start);
                }
                break;
            };
            let end = start + 2 + end + 2;
            push_frame(buf[start..end].to_vec());
            buf.drain(..end);
        }
        if buf.len() > 8 * 1024 * 1024 {
            buf.clear();
        }
    }
}

struct Running {
    child: Child,
    wanted: Wanted,
    hwnd: usize,
}

/// Surveille l'état du live : démarre la capture quand l'encart est affiché, l'arrête sinon
pub fn spawn_supervisor(state: Arc<Mutex<FullLiveState>>) {
    spawn_frame_finder(Arc::clone(&state));
    thread::spawn(move || {
        let mut running: Option<Running> = None;
        let mut ffmpeg: Option<String> = None;
        let mut last_restore = Instant::now() - Duration::from_secs(10);
        let mut retry_at = Instant::now();
        loop {
            thread::sleep(Duration::from_millis(400));
            set_on_air(running.is_some());
            let (visible, auto, manual) = match state.lock() {
                Ok(st) => (
                    st.spotify_lyrics_visible,
                    st.spotify_auto_frame,
                    [st.spotify_crop_left, st.spotify_crop_top, st.spotify_crop_right, st.spotify_crop_bottom].map(|v| v.min(95) * 10),
                ),
                Err(_) => continue,
            };
            // Mode automatique : on attend d'avoir trouvé le cadre des paroles (pour ne pas montrer tout Spotify)
            let crop = if auto { auto_frame() } else { Some(manual) };
            let Some(crop) = crop else {
                if let Some(mut r) = running.take() {
                    let _ = r.child.kill();
                    let _ = r.child.wait();
                }
                set_on_air(false);
                if visible {
                    set_status("⏳ Pas de paroles à montrer : l'encart est caché sur le live.");
                } else {
                    set_status("");
                }
                continue;
            };
            let wanted = Wanted { crop };

            // Capture en cours : arrêt si l'encart est masqué, si le recadrage change ou si FFmpeg s'est arrêté
            if let Some(r) = running.as_mut() {
                let exited = matches!(r.child.try_wait(), Ok(Some(_)));
                if !visible || r.wanted != wanted || exited {
                    let _ = r.child.kill();
                    let _ = r.child.wait();
                    running = None;
                    if exited && visible {
                        set_status("⚠️ La capture s'est arrêtée (Spotify fermé ou relancé ?) : nouvel essai…");
                        retry_at = Instant::now() + Duration::from_secs(2);
                    }
                } else {
                    // Spotify réduit : plus aucune image, on le réaffiche sans lui donner le focus
                    let hwnd = HWND(r.hwnd as *mut _);
                    if is_minimized(hwnd) && last_restore.elapsed() > Duration::from_secs(1) {
                        crate::stream_engine::unminimize(hwnd);
                        last_restore = Instant::now();
                    }
                    continue;
                }
            }

            if !visible {
                set_status("");
                continue;
            }
            if Instant::now() < retry_at {
                continue;
            }

            if ffmpeg.is_none() {
                set_status("⏳ Recherche de FFmpeg…");
                ffmpeg = crate::stream_engine::resolve_ffmpeg(&StreamConfig::load());
                if ffmpeg.is_none() {
                    set_status("❌ FFmpeg 8 (ou plus récent) introuvable : choisis-le dans l'onglet 📡 Stream.");
                    retry_at = Instant::now() + Duration::from_secs(10);
                    continue;
                }
            }
            let Some(hwnd) = find_spotify_window() else {
                set_status("❌ Spotify n'est pas ouvert : lance-le et ouvre la vue Paroles.");
                retry_at = Instant::now() + Duration::from_secs(2);
                continue;
            };
            if is_minimized(hwnd) {
                crate::stream_engine::unminimize(hwnd);
                thread::sleep(Duration::from_millis(500));
            }
            let child = Command::new(ffmpeg.as_deref().unwrap_or("ffmpeg"))
                .args(["-hide_banner", "-loglevel", "error", "-filter_complex", &filter_graph(hwnd, wanted.crop)])
                .args(["-c:v", "mjpeg", "-q:v", "4", "-f", "mjpeg", "pipe:1"])
                .creation_flags(CREATE_NO_WINDOW)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn();
            match child {
                Ok(mut child) => {
                    if let Some(out) = child.stdout.take() {
                        thread::spawn(move || read_jpegs(out));
                    }
                    set_status("✅ Capture de Spotify en cours");
                    running = Some(Running { child, wanted, hwnd: hwnd.0 as usize });
                }
                Err(e) => {
                    set_status(&format!("❌ FFmpeg n'a pas pu démarrer ({e})."));
                    retry_at = Instant::now() + Duration::from_secs(5);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoupe_les_jpeg() {
        let mut data = vec![0x00, 0xFF, 0xD8, 1, 2, 3, 0xFF, 0xD9];
        data.extend_from_slice(&[0xFF, 0xD8, 9, 0xFF, 0xD9, 0xAA]);
        let before = latest().map(|(s, _)| s).unwrap_or(0);
        read_jpegs(&data[..]);
        let (seq, jpeg) = latest().unwrap();
        assert_eq!(seq, before + 2);
        assert_eq!(&jpeg[..], &[0xFF, 0xD8, 9, 0xFF, 0xD9]);
    }

    #[test]
    fn recadrage_en_pourcentage() {
        let g = filter_graph(HWND(42 as *mut _), [100, 0, 200, 50]);
        assert!(g.contains("hwnd=42"));
        assert!(g.contains("crop=w='iw*0.7000':h='ih*0.9500':x='iw*0.1000':y='ih*0.0000'"));
        assert!(!filter_graph(HWND(42 as *mut _), [0, 0, 0, 0]).contains("crop="));
        // Jamais moins de 5 % de la fenêtre
        assert!(filter_graph(HWND(42 as *mut _), [600, 0, 600, 0]).contains("w='iw*0.0500'"));
    }

    /// Essai sur la vraie fenêtre Spotify :
    /// cargo test --release --bin Telecommande_Live_Rust spotify_reel -- --ignored --nocapture
    #[test]
    #[ignore]
    fn spotify_reel() {
        use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
        use windows::Win32::UI::Accessibility::{CUIAutomation, IUIAutomation};
        let uia: IUIAutomation = unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap()
        };
        let hwnd = find_spotify_window().expect("Spotify n'est pas ouvert");
        for _ in 0..3 {
            let t = Instant::now();
            println!("{:?} en {:?}", detect_lyrics_frame(&uia, hwnd), t.elapsed());
            thread::sleep(Duration::from_millis(800));
        }
    }

    fn node(parent: Option<usize>, l: i32, t: i32, r: i32, b: i32, text_len: usize) -> Node {
        Node { parent, clip: Rect { l, t, r, b }, own: Rect { l, t, r, b }, text_len }
    }

    #[test]
    fn trouve_le_cadre_des_paroles() {
        let win = Rect { l: 0, t: 0, r: 1000, b: 800 };
        // 0 fenêtre ; 1 panneau de crédits : 16 séparateurs « , » sur une même ligne, plus 3 titres
        let mut nodes = vec![node(None, 0, 0, 1000, 800, 0)];
        nodes.push(node(Some(0), 0, 0, 600, 700, 0));
        for _ in 0..16 {
            nodes.push(node(Some(1), 0, 300, 600, 320, 2));
        }
        for i in 0..3 {
            nodes.push(node(Some(1), 0, 400 + i * 40, 600, 430 + i * 40, 20));
        }
        let before = nodes.len();
        assert!(pick_lyrics_frame(&nodes, win).is_none(), "le panneau des crédits n'est pas des paroles");
        // Zone qui défile, puis conteneur des paroles (plus grand, rogné par la zone)
        let scroll = nodes.len();
        nodes.push(node(Some(0), 650, 100, 950, 600, 0));
        let lyrics = nodes.len();
        nodes.push(node(Some(scroll), 650, 100, 950, 1600, 0));
        for i in 0..12 {
            let line = nodes.len();
            nodes.push(node(Some(lyrics), 650, 100 + i * 50, 950, 140 + i * 50, 0)); // bloc de la ligne
            nodes[line].clip = nodes[line].clip.intersect(&Rect { l: 650, t: 100, r: 950, b: 600 });
            nodes.push(node(Some(line), 700, 100 + i * 50, 900, 140 + i * 50, 25)); // texte de la ligne
        }
        nodes[lyrics].clip = nodes[lyrics].clip.intersect(&Rect { l: 650, t: 100, r: 950, b: 600 });
        let (crop, lines) = pick_lyrics_frame(&nodes, win).unwrap();
        assert_eq!(lines, 12);
        // Lignes de 700 à 900 px, plus 16 px de marge ; en hauteur, la partie visible (100 à 600)
        assert_eq!(crop, [684, 125, 84, 250]);

        // Vue agrandie : lignes larges mais annoncées au-dessus de la fenêtre -> fenêtre entière
        let mut big = vec![node(None, 0, 0, 1000, 800, 0)];
        big.push(node(Some(0), 0, -2000, 1000, -1100, 0)); // zone qui défile, mal placée
        big[1].clip = big[1].clip.intersect(&win);
        let cont = big.len();
        big.push(node(Some(1), 80, -1700, 920, 4000, 0));
        big[cont].clip = big[cont].clip.intersect(&big[1].clip);
        for i in 0..20 {
            let line = big.len();
            big.push(node(Some(cont), 80, -1700 + i * 60, 920, -1650 + i * 60, 0));
            big.push(node(Some(line), 80, -1700 + i * 60, 900, -1650 + i * 60, 30));
        }
        assert_eq!(pick_lyrics_frame(&big, win).unwrap().0, [FULL_WINDOW_BORDER; 4]);
        // Mais des lignes étroites (bloc du panneau de droite) hors de vue : rien
        for n in big.iter_mut().skip(2) {
            n.own.r = n.own.l + 250;
        }
        assert!(pick_lyrics_frame(&big, win).is_none());
        assert!(before < nodes.len());
    }
}
