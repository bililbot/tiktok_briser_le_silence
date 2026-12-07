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

/// Réglages de capture lus dans l'état du live
#[derive(Clone, PartialEq)]
struct Wanted {
    crop: [u32; 4],
}

fn filter_graph(hwnd: HWND, crop: [u32; 4]) -> String {
    let pct = |v: u32| v.min(45) as f64 / 100.0;
    let (l, t, r, b) = (pct(crop[0]), pct(crop[1]), pct(crop[2]), pct(crop[3]));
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
    thread::spawn(move || {
        let mut running: Option<Running> = None;
        let mut ffmpeg: Option<String> = None;
        let mut last_restore = Instant::now() - Duration::from_secs(10);
        let mut retry_at = Instant::now();
        loop {
            thread::sleep(Duration::from_millis(400));
            let (visible, wanted) = match state.lock() {
                Ok(st) => (
                    st.spotify_lyrics_visible,
                    Wanted { crop: [st.spotify_crop_left, st.spotify_crop_top, st.spotify_crop_right, st.spotify_crop_bottom] },
                ),
                Err(_) => continue,
            };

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
        let g = filter_graph(HWND(42 as *mut _), [10, 0, 20, 5]);
        assert!(g.contains("hwnd=42"));
        assert!(g.contains("crop=w='iw*0.7000':h='ih*0.9500':x='iw*0.1000':y='ih*0.0000'"));
        assert!(!filter_graph(HWND(42 as *mut _), [0, 0, 0, 0]).contains("crop="));
    }
}
