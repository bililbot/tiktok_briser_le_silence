//! Spectre du son qui sort du PC (2.6.0) : capture « loopback » WASAPI de la sortie audio par défaut,
//! FFT de 2048 points, 28 bandes en échelle logarithmique (basses à gauche, aigus à droite).
//! Le résultat est lu par la route HTTP /audio, que les scènes interrogent ~30 fois par seconde
//! pour dessiner de vraies barres de son.

use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::{
    Media::Audio::{
        eConsole, eMultimedia, eRender, IAudioCaptureClient, IAudioClient, IMMDevice, IMMDeviceEnumerator,
        MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX,
        WAVEFORMATEXTENSIBLE,
    },
    System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED},
};

pub const BAND_COUNT: usize = 28;
const FFT_SIZE: usize = 2048;
const MIN_FREQ: f32 = 40.0;
const MAX_FREQ: f32 = 16_000.0;
/// Plancher et plafond en dB pour ramener chaque bande entre 0 et 1
const DB_FLOOR: f32 = -62.0;
const DB_CEIL: f32 = -8.0;

#[derive(Clone, Copy)]
pub struct SpectrumSnapshot {
    pub bands: [f32; BAND_COUNT],
    /// Vrai quand du son a été capturé dans les 400 dernières ms
    pub active: bool,
}

struct Shared {
    bands: [f32; BAND_COUNT],
    last_audio: Option<Instant>,
}

static SPECTRUM: Mutex<Shared> = Mutex::new(Shared { bands: [0.0; BAND_COUNT], last_audio: None });

/// Dernier spectre calculé (bandes à 0 et `active` faux quand rien ne joue)
pub fn spectrum_snapshot() -> SpectrumSnapshot {
    let s = SPECTRUM.lock().unwrap_or_else(|e| e.into_inner());
    SpectrumSnapshot {
        bands: s.bands,
        active: s.last_audio.map(|t| t.elapsed() < Duration::from_millis(400)).unwrap_or(false),
    }
}

/// Lance le fil de capture (se reconnecte tout seul si la sortie audio change ou disparaît)
pub fn spawn_spectrum_thread() {
    thread::spawn(|| {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let mut analyzer = Analyzer::new();
        loop {
            // Une session de capture dure tant que la sortie par défaut ne change pas et ne renvoie pas d'erreur
            let _ = unsafe { run_capture_session(&mut analyzer) };
            analyzer.decay_to_silence();
            thread::sleep(Duration::from_millis(1500));
        }
    });
}

fn default_render_device(enumerator: &IMMDeviceEnumerator) -> Option<IMMDevice> {
    unsafe {
        enumerator
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .or_else(|_| enumerator.GetDefaultAudioEndpoint(eRender, eConsole))
            .ok()
    }
}

fn device_id(device: &IMMDevice) -> String {
    unsafe {
        match device.GetId() {
            Ok(p) => {
                let s = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as *const _));
                s
            }
            Err(_) => String::new(),
        }
    }
}

/// Format des échantillons fournis par Windows
#[derive(Clone, Copy, PartialEq)]
enum SampleKind {
    F32,
    I16,
    I32,
}

unsafe fn run_capture_session(analyzer: &mut Analyzer) -> windows::core::Result<()> {
    let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let Some(device) = default_render_device(&enumerator) else {
        return Ok(());
    };
    let id = device_id(&device);
    let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;

    let fmt_ptr = client.GetMixFormat()?;
    let fmt: WAVEFORMATEX = *fmt_ptr;
    let channels = fmt.nChannels.max(1) as usize;
    let sample_rate = fmt.nSamplesPerSec.max(8000) as f32;
    let bits = fmt.wBitsPerSample;
    let tag = fmt.wFormatTag;
    let kind = if tag == 0xFFFE {
        // WAVEFORMATEXTENSIBLE : le sous-format dit si c'est du flottant (3) ou de l'entier (1)
        let ext: WAVEFORMATEXTENSIBLE = std::ptr::read_unaligned(fmt_ptr as *const WAVEFORMATEXTENSIBLE);
        let sub = ext.SubFormat.data1;
        match (sub, bits) {
            (3, 32) => Some(SampleKind::F32),
            (1, 16) => Some(SampleKind::I16),
            (1, 32) => Some(SampleKind::I32),
            _ => None,
        }
    } else {
        match (tag, bits) {
            (3, 32) => Some(SampleKind::F32),
            (1, 16) => Some(SampleKind::I16),
            (1, 32) => Some(SampleKind::I32),
            _ => None,
        }
    };
    let init = client.Initialize(
        AUDCLNT_SHAREMODE_SHARED,
        AUDCLNT_STREAMFLAGS_LOOPBACK,
        200_000, // tampon de 20 ms (unités de 100 ns)
        0,
        fmt_ptr,
        None,
    );
    CoTaskMemFree(Some(fmt_ptr as *const _));
    init?;
    let Some(kind) = kind else {
        return Ok(()); // format inconnu : pas de spectre, les scènes gardent l'ancienne animation
    };
    analyzer.set_sample_rate(sample_rate);

    let capture: IAudioCaptureClient = client.GetService()?;
    client.Start()?;

    let mut last_device_check = Instant::now();
    let mut last_fft = Instant::now();
    let result = loop {
        thread::sleep(Duration::from_millis(10));

        // La sortie audio par défaut a changé (casque branché, etc.) : on recommence la capture
        if last_device_check.elapsed() > Duration::from_secs(2) {
            last_device_check = Instant::now();
            if default_render_device(&enumerator).map(|d| device_id(&d)) != Some(id.clone()) {
                break Ok(());
            }
        }

        let mut got_audio = false;
        loop {
            let packet = match capture.GetNextPacketSize() {
                Ok(n) => n,
                Err(e) => return Err(e),
            };
            if packet == 0 {
                break;
            }
            let mut data: *mut u8 = std::ptr::null_mut();
            let mut frames: u32 = 0;
            let mut flags: u32 = 0;
            capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
            let silent = flags & 0x2 != 0; // AUDCLNT_BUFFERFLAGS_SILENT
            let n = frames as usize * channels;
            if silent || data.is_null() {
                analyzer.push_silence(frames as usize);
            } else {
                got_audio = true;
                match kind {
                    SampleKind::F32 => {
                        let s = std::slice::from_raw_parts(data as *const f32, n);
                        analyzer.push_frames(s.chunks_exact(channels).map(|f| f.iter().sum::<f32>() / channels as f32));
                    }
                    SampleKind::I16 => {
                        let s = std::slice::from_raw_parts(data as *const i16, n);
                        analyzer.push_frames(
                            s.chunks_exact(channels)
                                .map(|f| f.iter().map(|&v| v as f32 / 32768.0).sum::<f32>() / channels as f32),
                        );
                    }
                    SampleKind::I32 => {
                        let s = std::slice::from_raw_parts(data as *const i32, n);
                        analyzer.push_frames(
                            s.chunks_exact(channels)
                                .map(|f| f.iter().map(|&v| v as f32 / 2_147_483_648.0).sum::<f32>() / channels as f32),
                        );
                    }
                }
            }
            capture.ReleaseBuffer(frames)?;
        }

        // ~33 calculs par seconde : assez pour une animation fluide, léger pour le processeur
        if last_fft.elapsed() >= Duration::from_millis(30) {
            last_fft = Instant::now();
            analyzer.compute(got_audio);
        }
    };
    let _ = client.Stop();
    result
}

struct Analyzer {
    ring: Vec<f32>,
    pos: usize,
    window: Vec<f32>,
    sample_rate: f32,
    edges: Vec<(usize, usize)>,
    smoothed: [f32; BAND_COUNT],
    last_audio: Option<Instant>,
    re: Vec<f32>,
    im: Vec<f32>,
    /// Niveau de référence du gain automatique (dB)
    ref_db: f32,
}

impl Analyzer {
    fn new() -> Self {
        let window = (0..FFT_SIZE)
            .map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (FFT_SIZE as f32 - 1.0)).cos())
            .collect();
        let mut a = Self {
            ring: vec![0.0; FFT_SIZE],
            pos: 0,
            window,
            sample_rate: 48_000.0,
            edges: Vec::new(),
            smoothed: [0.0; BAND_COUNT],
            last_audio: None,
            re: vec![0.0; FFT_SIZE],
            im: vec![0.0; FFT_SIZE],
            ref_db: DB_CEIL,
        };
        a.set_sample_rate(48_000.0);
        a
    }

    /// Bornes (en cases de FFT) des 28 bandes, réparties en échelle logarithmique de 40 Hz à 16 kHz
    fn set_sample_rate(&mut self, sr: f32) {
        self.sample_rate = sr;
        let bin_hz = sr / FFT_SIZE as f32;
        let max_bin = FFT_SIZE / 2 - 1;
        let max_freq = MAX_FREQ.min(sr / 2.0 - bin_hz);
        let ratio = max_freq / MIN_FREQ;
        let mut edges = Vec::with_capacity(BAND_COUNT);
        let mut prev_hi = 0usize;
        for b in 0..BAND_COUNT {
            let f_lo = MIN_FREQ * ratio.powf(b as f32 / BAND_COUNT as f32);
            let f_hi = MIN_FREQ * ratio.powf((b + 1) as f32 / BAND_COUNT as f32);
            let mut lo = ((f_lo / bin_hz).floor() as usize).clamp(1, max_bin);
            let mut hi = ((f_hi / bin_hz).ceil() as usize).clamp(1, max_bin);
            // Les bandes basses sont plus étroites qu'une case : on évite de répéter la même case
            if lo <= prev_hi && b > 0 {
                lo = (prev_hi + 1).min(max_bin);
            }
            if hi < lo {
                hi = lo;
            }
            prev_hi = hi;
            edges.push((lo, hi));
        }
        self.edges = edges;
    }

    fn push_frames(&mut self, frames: impl Iterator<Item = f32>) {
        for v in frames {
            self.ring[self.pos] = v;
            self.pos = (self.pos + 1) % FFT_SIZE;
        }
        self.last_audio = Some(Instant::now());
    }

    fn push_silence(&mut self, frames: usize) {
        for _ in 0..frames.min(FFT_SIZE) {
            self.ring[self.pos] = 0.0;
            self.pos = (self.pos + 1) % FFT_SIZE;
        }
    }

    fn decay_to_silence(&mut self) {
        self.ring.iter_mut().for_each(|v| *v = 0.0);
        self.smoothed = [0.0; BAND_COUNT];
        self.publish();
    }

    fn compute(&mut self, got_audio: bool) {
        // Plus aucun paquet depuis un moment (rien ne joue) : les barres retombent doucement
        let recent = self.last_audio.map(|t| t.elapsed() < Duration::from_millis(250)).unwrap_or(false);
        if !got_audio && !recent {
            for v in self.smoothed.iter_mut() {
                *v *= 0.80;
            }
            self.publish();
            return;
        }
        for i in 0..FFT_SIZE {
            self.re[i] = self.ring[(self.pos + i) % FFT_SIZE] * self.window[i];
            self.im[i] = 0.0;
        }
        fft_in_place(&mut self.re, &mut self.im);

        let norm = 2.0 / (FFT_SIZE as f32 * 0.5); // fenêtre de Hann : gain moyen 0,5
        let mut dbs = [DB_FLOOR; BAND_COUNT];
        for (b, &(lo, hi)) in self.edges.iter().enumerate() {
            let mut peak = 0.0f32;
            for k in lo..=hi {
                let mag = (self.re[k] * self.re[k] + self.im[k] * self.im[k]).sqrt() * norm;
                peak = peak.max(mag);
            }
            // Relèvement des aigus, naturellement bien plus faibles, pour un affichage équilibré
            let tilt = 1.0 + 7.0 * (b as f32 / (BAND_COUNT - 1) as f32).powf(1.5);
            dbs[b] = 20.0 * (peak * tilt).max(1e-7).log10();
        }
        // Gain automatique : la référence suit le niveau le plus fort récent (montée immédiate,
        // descente d'environ 2 dB par seconde), pour des barres vivantes même à faible volume
        let loudest = dbs.iter().cloned().fold(DB_FLOOR, f32::max);
        self.ref_db = if loudest > self.ref_db { loudest } else { self.ref_db - 0.065 };
        self.ref_db = self.ref_db.clamp(-52.0, DB_CEIL);
        let ceil = self.ref_db + 1.0;
        let floor = ceil - (DB_CEIL - DB_FLOOR);
        for b in 0..BAND_COUNT {
            let level = ((dbs[b] - floor) / (ceil - floor)).clamp(0.0, 1.0);
            // Montée immédiate, descente progressive : les coups de basse « claquent », le reste glisse
            let s = &mut self.smoothed[b];
            *s = if level > *s { level } else { *s * 0.82 + level * 0.18 };
        }
        self.publish();
    }

    fn publish(&self) {
        if let Ok(mut s) = SPECTRUM.lock() {
            s.bands = self.smoothed;
            s.last_audio = self.last_audio;
        }
    }
}

/// FFT radix-2 en place (taille puissance de 2)
fn fft_in_place(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * std::f32::consts::PI / len as f32;
        let (w_re, w_im) = (ang.cos(), ang.sin());
        let half = len / 2;
        let mut start = 0;
        while start < n {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in 0..half {
                let a = start + k;
                let b = a + half;
                let tr = re[b] * cr - im[b] * ci;
                let ti = re[b] * ci + im[b] * cr;
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                let ncr = cr * w_re - ci * w_im;
                ci = cr * w_im + ci * w_re;
                cr = ncr;
            }
            start += len;
        }
        len <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_sinusoide_allume_la_bonne_bande() {
        let mut a = Analyzer::new();
        a.set_sample_rate(48_000.0);
        // 1 kHz à amplitude 0,5
        let tone: Vec<f32> = (0..FFT_SIZE * 2)
            .map(|i| 0.5 * (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / 48_000.0).sin())
            .collect();
        a.push_frames(tone.into_iter());
        a.compute(true);
        let s = a.smoothed;
        let best = (0..BAND_COUNT).max_by(|&x, &y| s[x].partial_cmp(&s[y]).unwrap()).unwrap();
        let (lo, hi) = a.edges[best];
        let bin_hz = 48_000.0 / FFT_SIZE as f32;
        assert!(lo as f32 * bin_hz <= 1050.0 && hi as f32 * bin_hz >= 950.0, "bande {best} = {lo}..{hi}");
        assert!(s[best] > 0.8);
        assert!(s[0] < 0.2 && s[BAND_COUNT - 1] < 0.3);
    }

    /// Capture réelle de la sortie audio du PC pendant 3 s (manuel : cargo test -- --ignored capture_reelle --nocapture)
    #[test]
    #[ignore]
    fn capture_reelle() {
        spawn_spectrum_thread();
        let mut max = [0.0f32; BAND_COUNT];
        let mut actifs = 0;
        for _ in 0..100 {
            thread::sleep(Duration::from_millis(30));
            let s = spectrum_snapshot();
            if s.active {
                actifs += 1;
            }
            for (m, v) in max.iter_mut().zip(s.bands.iter()) {
                *m = m.max(*v);
            }
        }
        println!("instantanés avec son : {actifs}/100");
        println!("maximum par bande : {:?}", max.iter().map(|v| (v * 100.0).round() as i32).collect::<Vec<_>>());
    }

    #[test]
    fn le_silence_donne_des_barres_a_zero() {
        let mut a = Analyzer::new();
        a.push_frames(std::iter::repeat(0.0).take(FFT_SIZE));
        a.compute(true);
        assert!(a.smoothed.iter().all(|&v| v < 0.01));
    }
}
