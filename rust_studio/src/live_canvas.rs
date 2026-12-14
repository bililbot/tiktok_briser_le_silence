//! Recadrage automatique du Stream (2.17.0) : trouve l'image du live dans une capture de TikTok LIVE Studio.
//!
//! TikTok LIVE Studio ne décrit pas son interface à Windows (UI Automation vide) : on cherche donc l'aperçu
//! du live sur l'image. Il est au milieu de la fenêtre, entouré du fond uni de TikTok LIVE Studio, et a la
//! forme 16:9 (paysage) ou 9:16 (portrait).
//!
//! 1. Depuis le centre, on va vers la gauche puis vers la droite jusqu'à la première colonne unie
//!    (même couleur sur une bande verticale au milieu) : ce sont les bords gauche et droit.
//! 2. Pareil vers le haut et vers le bas, avec des lignes unies sur la partie centrale de la largeur trouvée.
//! 3. Les quatre bords doivent avoir la même couleur (le fond de TikTok) et le cadre la forme 16:9 ou 9:16 ;
//!    sinon on ne recadre pas (le recadrage à la main sert alors).

use image::RgbaImage;

/// Écart toléré entre deux pixels d'une même zone unie (par canal)
const UNI_TOL: i32 = 6;
/// Écart toléré entre les couleurs de fond trouvées sur les quatre côtés
const BG_TOL: i32 = 10;
/// Écart toléré sur la forme (16:9 ou 9:16)
const RATIO_TOL: f64 = 0.04;

fn px(img: &RgbaImage, x: u32, y: u32) -> [i32; 3] {
    let p = img.get_pixel(x, y).0;
    [p[0] as i32, p[1] as i32, p[2] as i32]
}

fn close(a: [i32; 3], b: [i32; 3], tol: i32) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() <= tol)
}

/// Couleur de la colonne x entre y0 et y1 si elle est unie
fn uniform_col(img: &RgbaImage, x: u32, y0: u32, y1: u32) -> Option<[i32; 3]> {
    let c = px(img, x, y0);
    (y0..y1).step_by(2).all(|y| close(px(img, x, y), c, UNI_TOL)).then_some(c)
}

/// Couleur de la ligne y entre x0 et x1 si elle est unie
fn uniform_row(img: &RgbaImage, y: u32, x0: u32, x1: u32) -> Option<[i32; 3]> {
    let c = px(img, x0, y);
    (x0..x1).step_by(2).all(|x| close(px(img, x, y), c, UNI_TOL)).then_some(c)
}

/// Recadrage (gauche, haut, droite, bas) en pixels qui ne garde que l'image du live
pub fn find_live_canvas(img: &RgbaImage) -> Option<[u32; 4]> {
    let (w, h) = img.dimensions();
    if w < 200 || h < 200 {
        return None;
    }
    let (cx, cy) = (w / 2, h / 2);

    // 1. Bords gauche et droit : colonnes unies sur une bande verticale de ±12 % de la hauteur autour du centre.
    //    Il peut y en avoir dans l'image du live (encart au fond uni, rond de la caméra) : on les note toutes,
    //    de l'intérieur vers l'extérieur, puis on essaie chaque paire de même couleur jusqu'à trouver un cadre
    //    complet (bords haut et bas de cette couleur, forme 16:9 ou 9:16).
    let (y0, y1) = (cy - h * 12 / 100, cy + h * 12 / 100);
    let left: Vec<(u32, [i32; 3])> = (0..cx).rev().filter_map(|x| uniform_col(img, x, y0, y1).map(|c| (x, c))).collect();
    let right: Vec<(u32, [i32; 3])> = (cx..w).filter_map(|x| uniform_col(img, x, y0, y1).map(|c| (x, c))).collect();
    let mut tried: Vec<[i32; 3]> = Vec::new();
    for lo in &left {
        // Une couleur déjà essayée (colonnes voisines d'un même aplat) ne donnera pas mieux
        if tried.iter().any(|c| close(*c, lo.1, 2)) {
            continue;
        }
        tried.push(lo.1);
        if tried.len() > 40 {
            break;
        }
        let Some(ro) = right.iter().find(|ro| close(ro.1, lo.1, BG_TOL)) else { continue };
        if let Some(found) = frame_between(img, lo.0 + 1, ro.0, lo.1) {
            return Some(found);
        }
    }
    None
}

/// Cadre entre les colonnes l (incluse) et r (exclue), de fond `bg` : bords haut et bas, affinage, forme
fn frame_between(img: &RgbaImage, l: u32, r: u32, bg: [i32; 3]) -> Option<[u32; 4]> {
    let (w, h) = img.dimensions();
    let cy = h / 2;
    if r <= l + 200 {
        return None;
    }

    // 2. Bords haut et bas : lignes unies sur les 60 % du milieu de la largeur, de la couleur du fond
    let (x0, x1) = (l + (r - l) / 5, r - (r - l) / 5);
    let is_bg_row = |y: u32| uniform_row(img, y, x0, x1).map(|c| close(c, bg, BG_TOL)).unwrap_or(false);
    let top_out = (0..cy).rev().find(|&y| is_bg_row(y))?;
    let bottom_out = (cy..h).find(|&y| is_bg_row(y))?;
    let (mut t, mut b) = (top_out + 1, bottom_out);
    if b <= t + 100 {
        return None;
    }

    // Affinage : un bord qui est encore presque tout entier de la couleur du fond (bruit, ombre) est rentré,
    // de 3 % de la taille au plus
    let mostly_bg_row = |y: u32, l: u32, r: u32| {
        let n = (l..r).step_by(2).filter(|&x| close(px(img, x, y), bg, BG_TOL)).count();
        n * 100 >= ((r - l) / 2) as usize * 90
    };
    let mostly_bg_col = |x: u32, t: u32, b: u32| {
        let n = (t..b).step_by(2).filter(|&y| close(px(img, x, y), bg, BG_TOL)).count();
        n * 100 >= ((b - t) / 2) as usize * 90
    };
    let (mut l, mut r) = (l, r);
    let (max_x, max_y) = ((r - l) * 3 / 100, (b - t) * 3 / 100);
    for _ in 0..max_y {
        if mostly_bg_row(t, l, r) { t += 1 } else { break }
    }
    for _ in 0..max_y {
        if mostly_bg_row(b - 1, l, r) { b -= 1 } else { break }
    }
    for _ in 0..max_x {
        if mostly_bg_col(l, t, b) { l += 1 } else { break }
    }
    for _ in 0..max_x {
        if mostly_bg_col(r - 1, t, b) { r -= 1 } else { break }
    }

    // 3. Forme 16:9 ou 9:16
    let ratio = (r - l) as f64 / (b - t) as f64;
    // 2.19.1 : en mode « Invités multiples », l'image du live (hôte + cases des invités) est presque carrée.
    // On accepte donc toute forme entre 9:16 et 16:9 (à 4 % près).
    let ok = ratio >= 9.0 / 16.0 * (1.0 - RATIO_TOL) && ratio <= 16.0 / 9.0 * (1.0 + RATIO_TOL);
    if !ok {
        return None;
    }
    Some([l, t, w - r, h - b])
}
#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    /// Fenêtre factice : fond uni, panneaux sur les côtés, aperçu 16:9 au contenu varié
    fn fake_window(canvas: (u32, u32, u32, u32)) -> RgbaImage {
        let (w, h) = (1920, 960);
        let mut img = RgbaImage::from_pixel(w, h, Rgba([15, 15, 16, 255]));
        for y in 0..h {
            for x in 0..390 {
                img.put_pixel(x, y, Rgba([24, 24, 28, 255])); // panneau de gauche
            }
            for x in 1530..w {
                img.put_pixel(x, y, Rgba([24, 24, 28, 255])); // panneau de droite
            }
        }
        // Barre d'outils sous l'aperçu (unie mais d'une autre couleur, avec des boutons)
        for y in 860..925 {
            for x in 460..1460 {
                let v = if x % 50 < 25 { 40 } else { 200 };
                img.put_pixel(x, y, Rgba([v, v, v, 255]));
            }
        }
        let (l, t, r, b) = canvas;
        for y in t..b {
            for x in l..r {
                let v = ((x * 7 + y * 13) % 200) as u8 + 20;
                img.put_pixel(x, y, Rgba([v, v / 2, 255 - v, 255]));
            }
        }
        img
    }

    /// Ajoute un aplat orange (le rond de la caméra) dans la moitié droite de l'aperçu
    fn with_camera(mut img: RgbaImage, x0: u32, x1: u32) -> RgbaImage {
        for y in 300..720 {
            for x in x0..x1 {
                img.put_pixel(x, y, Rgba([228, 152, 80, 255]));
            }
        }
        img
    }

    #[test]
    fn saute_un_encart_uni_et_la_camera() {
        // Encart « DÉBAT » au fond uni dans la moitié gauche, avec du texte au milieu (colonnes unies au bord)
        let mut img = with_camera(fake_window((421, 236, 1499, 842)), 1100, 1480);
        for y in 385..755 {
            for x in 436..824 {
                let txt = (445..815).contains(&x) && (470..720).contains(&y) && (x + y) % 9 < 3;
                let c = if txt { [240, 240, 240, 255] } else { [28, 22, 40, 255] };
                img.put_pixel(x, y, Rgba(c));
            }
        }
        // Barre d'outils au-dessus de l'aperçu
        for y in 177..228 {
            for x in 699..1219 {
                let v = if x % 40 < 6 { 200 } else { 40 };
                img.put_pixel(x, y, Rgba([v, v, v, 255]));
            }
        }
        assert_eq!(find_live_canvas(&img), Some([421, 236, 1920 - 1499, 960 - 842]));
    }

    #[test]
    fn saute_le_rond_de_la_camera() {
        let img = with_camera(fake_window((421, 202, 1499, 808)), 1100, 1480);
        assert_eq!(find_live_canvas(&img), Some([421, 202, 1920 - 1499, 960 - 808]));
    }

    #[test]
    fn trouve_l_apercu_16_9() {
        let img = fake_window((421, 202, 1499, 808));
        assert_eq!(find_live_canvas(&img), Some([421, 202, 1920 - 1499, 960 - 808]));
    }

    #[test]
    fn trouve_l_apercu_9_16() {
        // 9:16 : 340 x 604
        let img = fake_window((790, 200, 1130, 804));
        assert_eq!(find_live_canvas(&img), Some([790, 200, 1920 - 1130, 960 - 804]));
    }

    #[test]
    fn trouve_l_apercu_des_invites_multiples() {
        // Hôte en haut, grille d'invités en bas : image presque carrée
        let img = fake_window((565, 120, 1355, 840));
        assert_eq!(find_live_canvas(&img), Some([565, 120, 1920 - 1355, 960 - 840]));
    }

    #[test]
    fn refuse_une_forme_bizarre() {
        let img = fake_window((500, 300, 1400, 700));
        assert_eq!(find_live_canvas(&img), None);
    }

    /// Essai sur une vraie capture : LIVE_CANVAS_IMG=chemin.jpg
    /// cargo test --release --bin Telecommande_Live_Rust apercu_reel -- --ignored --nocapture
    #[test]
    #[ignore]
    fn apercu_reel() {
        let path = std::env::var("LIVE_CANVAS_IMG").expect("LIVE_CANVAS_IMG");
        let img = image::open(path).unwrap().to_rgba8();
        println!("{:?} sur {:?}", find_live_canvas(&img), img.dimensions());
    }
}
