// Sous-titres des vidéos diffusées par Live Régie (commun aux scènes 9:16 et 16:9, servi par /subs.js).
//
// - Les sous-titres de la vidéo en cours sont lus sur /subs_data quand `subtitles_id` change.
// - La position de lecture vient du lecteur local (<video>) ou du lecteur YouTube intégré :
//   l'iframe (enablejsapi=1) envoie ses « infoDelivery » (currentTime, playerState) après un message « listening ».
// - Modes (`video_display_mode`) : "video" | "video_subs" | "audio_subs" (image cachée, son conservé).
// La scène appelle updateSubtitles(st) à chaque état reçu de la régie.
(function () {
    const SUBS_URL = "http://127.0.0.1:8765/subs_data";

    // Styles de l'encart (communs aux deux scènes). La taille du texte suit la largeur de l'encart (cqw).
    const css = document.createElement("style");
    css.textContent = `
        #subtitleWidget { display: none; z-index: 27; container-type: inline-size; }
        #subtitleWidget { ${/9:16/.test(document.title) ? "left: 4%; top: 64%; width: 92%;" : "left: 10%; top: 80%; width: 80%;"} }
        #subtitleWidget .subs-card {
            background: rgba(8, 8, 14, 0.84); border: 1px solid rgba(255, 255, 255, 0.14);
            border-radius: 0.6em; padding: 0.35em 0.9em; text-align: center;
            box-shadow: 0 8px 24px rgba(0, 0, 0, 0.7); transition: opacity 0.2s ease;
        }
        #subtitleWidget.idle .subs-card { opacity: 0; }
        #subtitleWidget .subs-text {
            color: #ffffff; font-family: 'Inter', 'Segoe UI', sans-serif; font-weight: 800; line-height: 1.25;
            white-space: pre-line; font-size: calc(3.4cqw * var(--subs-scale, 1));
            text-shadow: 0 2px 4px #000, 0 0 2px #000;
        }
        #subtitleWidget .subs-listening {
            display: none; color: #c4b5fd; font-family: 'Inter', 'Segoe UI', sans-serif; font-weight: 800;
            letter-spacing: 0.5px; text-transform: uppercase; margin-bottom: 0.15em;
            font-size: calc(2cqw * var(--subs-scale, 1));
        }
        /* Son + sous-titres : la vidéo joue toujours, son image est invisible */
        #videoWidget.audio-only { opacity: 0 !important; pointer-events: none !important; }
    `;
    document.head.appendChild(css);
    let cues = [];             // [[debut, fin, texte], ...] triés
    let loadedId = null;
    let loading = false;
    let mode = "video";
    let active = false;        // vidéo affichée sur le live
    let source = "local";
    let videoTitle = "";
    let lastText = null;

    // --- Lecteur YouTube : position de lecture reçue par postMessage ---
    let ytTime = 0, ytTimeAt = 0, ytPlaying = false, ytLastMsg = 0;

    window.addEventListener("message", (ev) => {
        if (!/^https:\/\/www\.youtube(-nocookie)?\.com$/.test(ev.origin)) return;
        let d = ev.data;
        if (typeof d === "string") { try { d = JSON.parse(d); } catch (e) { return; } }
        if (!d) return;
        // Fin de la vidéo YouTube (état 0) : la régie peut la retirer du live
        if ((d.event === "onStateChange" && d.info === 0) || (d.info && d.info.playerState === 0)) {
            if (typeof window.notifyVideoEnded === "function") window.notifyVideoEnded("youtube");
        }
        // Vidéo illisible (intégration interdite par son auteur, supprimée…) : une playlist passe à la suivante
        if (d.event === "onError") {
            if (typeof window.notifyVideoEnded === "function") window.notifyVideoEnded("youtube-error");
        }
        if (!d.info) return;
        ytLastMsg = performance.now();
        if (typeof d.info.currentTime === "number") { ytTime = d.info.currentTime; ytTimeAt = performance.now(); }
        if (typeof d.info.playerState === "number") {
            const wasPlaying = ytPlaying;
            ytPlaying = d.info.playerState === 1;
            if (wasPlaying !== ytPlaying) ytTimeAt = performance.now();
        }
    });

    function ytFrame() {
        const f = document.getElementById("ytIframePlayer");
        return f && f.src && f.contentWindow ? f : null;
    }

    // Demande à l'iframe d'envoyer sa position (à renouveler : l'iframe peut avoir été rechargée)
    setInterval(() => {
        const f = ytFrame();
        if (!f || performance.now() - ytLastMsg < 3000) return;
        f.contentWindow.postMessage(JSON.stringify({ event: "listening", id: "regie", channel: "widget" }), "*");
    }, 1000);

    // Commande au lecteur YouTube (utilisée aussi par les boutons lecture / pause / ±10 s de la régie)
    window.ytCommand = function (func, args) {
        const f = ytFrame();
        if (f) f.contentWindow.postMessage(JSON.stringify({ event: "command", func: func, args: args || [] }), "*");
    };
    window.ytIsPlaying = () => ytPlaying;
    window.ytCurrentTime = () => ytTime + (ytPlaying ? (performance.now() - ytTimeAt) / 1000 : 0);

    function currentTime() {
        if (source === "youtube") return window.ytCurrentTime();
        const v = document.getElementById("localVideoPlayer");
        return v ? v.currentTime : 0;
    }

    // Recherche dichotomique de la ligne à afficher
    function cueAt(t) {
        let lo = 0, hi = cues.length - 1;
        while (lo <= hi) {
            const mid = (lo + hi) >> 1;
            if (cues[mid][0] <= t) lo = mid + 1; else hi = mid - 1;
        }
        const c = cues[hi];
        return c && t < c[1] ? c[2] : "";
    }

    function loadCues(id) {
        if (loading) return;
        loading = true;
        fetch(SUBS_URL + "?t=" + Date.now(), { cache: "no-store" })
            .then(r => r.json())
            .then(j => { cues = Array.isArray(j.cues) ? j.cues : []; loadedId = j.id; lastText = null; })
            .catch(() => {})
            .finally(() => { loading = false; });
    }

    function render() {
        const w = document.getElementById("subtitleWidget");
        if (!w) return;
        const show = active && mode !== "video";
        w.style.display = show ? "block" : "none";
        if (!show) return;
        const text = cueAt(currentTime());
        if (text !== lastText) {
            lastText = text;
            const el = document.getElementById("subsText");
            el.textContent = text;
            el.classList.toggle("empty", !text);
        }
        // Entre deux phrases, l'encart s'efface (sauf en mode son seul, où « En écoute » reste affiché)
        w.classList.toggle("idle", !text && mode !== "audio_subs");
    }
    setInterval(render, 120);

    // Lecteur musique et barre du bas : affichés ou masqués depuis la régie (boutons Lecteur / Barre).
    // Appliqué seulement quand la régie change d'avis, pour laisser marcher le bouton « Barre Bas » de la scène.
    let lastHudOn = null, lastFooterOn = null;
    window.applySceneBars = function (st) {
        const hudOn = st.music_hud_visible !== false;
        const footerOn = st.footer_visible !== false;
        const hud = document.getElementById("musicWidget");
        const footer = document.getElementById("footerWidget");
        if (hud && hudOn !== lastHudOn) { lastHudOn = hudOn; hud.style.display = hudOn ? "" : "none"; }
        if (footer && footerOn !== lastFooterOn) { lastFooterOn = footerOn; footer.style.display = footerOn ? "block" : "none"; }
    };
    // Après « Réinitialiser positions », le choix de la régie est réappliqué au prochain état
    window.resetSceneBars = function () { lastHudOn = null; lastFooterOn = null; };

    window.updateSubtitles = function (st) {
        window.applySceneBars(st);
        mode = st.video_display_mode || "video";
        active = !!st.video_active;
        source = st.video_source_type === "youtube" ? "youtube" : "local";
        const id = st.subtitles_id || 0;
        if (id !== loadedId) loadCues(id);

        const w = document.getElementById("subtitleWidget");
        if (w) w.style.setProperty("--subs-scale", (st.subtitles_scale_pct || 100) / 100);

        // Son + sous-titres : la vidéo continue de jouer, seule son image est cachée
        const vw = document.getElementById("videoWidget");
        if (vw) vw.classList.toggle("audio-only", active && mode === "audio_subs");

        if (typeof window.updateVideoLayout === "function") window.updateVideoLayout(st);
        if (typeof window.updateSpotifyLyrics === "function") window.updateSpotifyLyrics(st);
        if (typeof window.updateWebcam === "function") window.updateWebcam(st);

        videoTitle = (st.video_title || "").replace(/^🔴\s*(YOUTUBE\s*:\s*)?/i, "").trim();
        const listening = document.getElementById("subsListening");
        if (listening) {
            const on = active && mode === "audio_subs";
            listening.style.display = on ? "block" : "none";
            if (on) listening.textContent = "🔊 En écoute" + (videoTitle && !/^[\w-]{11}$/.test(videoTitle) ? " : " + videoTitle : "");
        }
    };

    // ─────────────────────────────────────────────────────────────────────────────
    // Disposition pendant la vidéo (2.10.0)
    // - Quand une vidéo passe sur le live, la scène note la position de chaque encart puis applique
    //   la « disposition vidéo » : celle enregistrée par la régie (stage_layouts["<format>_video"]),
    //   sinon la vidéo en grand. Quand la vidéo s'arrête ou se termine, chaque encart reprend sa place.
    // - Pendant la vidéo, déplacer un encart enregistre la disposition vidéo (pas la disposition normale).
    // - Les encarts cochés dans la régie (`video_hide_during`) sont masqués le temps de la vidéo.
    // - Fin de vidéo (YouTube ou fichier) : signalée à la régie par /video_ended.
    // ─────────────────────────────────────────────────────────────────────────────
    const vlCss = document.createElement("style");
    vlCss.textContent = `.vl-hidden { visibility: hidden !important; }`;
    document.head.appendChild(vlCss);

    const VL_PROPS = ["left", "top", "width", "height", "bottom", "right"];
    // Éléments qui peuvent surgir sur la scène sans être des encarts déplaçables
    const VL_EXTRA_IDS = ["thanksBubble", "debateTimer", "jingleVideoOverlay"];
    let vlActive = false, vlSnapshot = null, vlResetId = null;
    let vlVideoKey = "", vlEndedSent = "", vlLoop = false;
    // Commande de lecture en cours, et moment où la vidéo a changé : pendant 4 s, une « fin » reçue vient
    // encore de l'ancienne vidéo (l'ancien lecteur répond avant d'être remplacé) et ne compte pas
    let vlCmdId = -1, vlChangedAt = 0;

    function vlFormat() { return (typeof STAGE_FORMAT !== "undefined" ? STAGE_FORMAT : "16_9") + "_video"; }
    function vlIds() { return typeof WIDGET_IDS !== "undefined" ? WIDGET_IDS : []; }

    function vlTakeSnapshot() {
        const s = {};
        vlIds().forEach(id => {
            const el = document.getElementById(id);
            if (!el) return;
            s[id] = {};
            VL_PROPS.forEach(p => { s[id][p] = el.style[p]; });
        });
        return s;
    }
    function vlRestore(s) {
        Object.keys(s || {}).forEach(id => {
            const el = document.getElementById(id);
            if (el) VL_PROPS.forEach(p => { el.style[p] = s[id][p]; });
        });
    }
    function vlDefault() {
        // Vidéo en grand, au centre ; les autres encarts gardent leur place
        return /9:16/.test(document.title)
            ? { videoWidget: { leftPct: 3, topPct: 20, widthPct: 94 } }
            : { videoWidget: { leftPct: 16, topPct: 10, widthPct: 68 } };
    }
    function vlApply(layout) {
        Object.keys(layout || {}).forEach(id => {
            const el = document.getElementById(id), c = layout[id];
            if (!el || !c || typeof c.leftPct !== "number") return;
            el.style.left = c.leftPct.toFixed(2) + "%";
            el.style.top = c.topPct.toFixed(2) + "%";
            el.style.bottom = "";
            el.style.width = c.widthPct.toFixed(2) + "%";
            el.style.height = c.heightPct ? c.heightPct.toFixed(2) + "%" : "";
        });
        if (typeof fitAllWidgets === "function") requestAnimationFrame(fitAllWidgets);
    }

    window.videoLayoutActive = () => vlActive;
    // Appelé par saveLayout() de la scène quand un encart est déplacé pendant la vidéo
    window.saveVideoLayout = function () {
        const stage = document.getElementById("stageRoot");
        if (!stage) return;
        const sw = stage.clientWidth || 1, sh = stage.clientHeight || 1;
        const layout = {};
        vlIds().forEach(id => {
            const el = document.getElementById(id);
            if (el && el.offsetWidth > 0) {
                layout[id] = {
                    leftPct: (el.offsetLeft / sw) * 100,
                    topPct: (el.offsetTop / sh) * 100,
                    widthPct: (el.offsetWidth / sw) * 100,
                    heightPct: el.style.height ? (el.offsetHeight / sh) * 100 : null
                };
            }
        });
        fetch("http://127.0.0.1:8765/layout_save", { method: "POST", body: JSON.stringify({ format: vlFormat(), layout }) }).catch(() => {});
    };

    window.notifyVideoEnded = function (src) {
        // vlVideoKey n'est rempli que si une vidéo est sur le live
        if (vlLoop || !vlVideoKey || vlEndedSent === vlVideoKey) return;
        if (performance.now() - vlChangedAt < 4000) return;
        vlEndedSent = vlVideoKey;
        fetch("http://127.0.0.1:8765/video_ended", { method: "POST", body: JSON.stringify({ key: vlVideoKey, source: src }) }).catch(() => {});
    };

    window.updateVideoLayout = function (st) {
        const on = !!st.video_active;
        const yt = st.video_source_type === "youtube";
        // En playlist, la vidéo ne boucle pas : sa fin fait partir la suivante
        vlLoop = yt ? (!!st.video_yt_loop && !st.yt_queue) : false;
        const key = on ? (yt ? "yt:" + (st.video_youtube_id || "") : "file:" + (st.video_file_path || "")) : "";
        // Nouvelle vidéo, ou même vidéo relancée (commande « play ») : sa fin pourra de nouveau être signalée
        const cmd = st.video_cmd_id || 0;
        if (key !== vlVideoKey || cmd !== vlCmdId) {
            if (key !== vlVideoKey) vlChangedAt = performance.now();
            vlVideoKey = key; vlCmdId = cmd; vlEndedSent = "";
        }

        const want = on && st.video_auto_layout !== false;
        const fromRegie = (st.stage_layouts || {})[vlFormat()] || {};
        const resetId = st.video_layout_reset_id || 0;
        if (want && !vlActive) {
            vlSnapshot = vlTakeSnapshot();
            vlActive = true;
            vlResetId = resetId;
            vlApply(Object.keys(fromRegie).length ? fromRegie : vlDefault());
        } else if (!want && vlActive) {
            vlActive = false;
            vlRestore(vlSnapshot);
            vlSnapshot = null;
            if (typeof fitAllWidgets === "function") requestAnimationFrame(fitAllWidgets);
        } else if (vlActive && resetId !== vlResetId) {
            // « Disposition vidéo par défaut » cliqué dans la régie pendant la vidéo
            vlResetId = resetId;
            vlRestore(vlSnapshot);
            vlApply(vlDefault());
        }

        // « Vidéo seule » (par défaut) : rien d'autre n'apparaît pendant la lecture, ni les encarts déjà affichés,
        // ni ceux qui surgiraient (remerciements, chrono, jingle vidéo). Le bouclier anti-raid reste visible.
        const solo = on && st.video_solo !== false;
        const keep = new Set(["videoWidget", "subtitleWidget"]);
        const ids = vlIds().concat(VL_EXTRA_IDS);
        const hide = new Set(on ? (solo ? ids.filter(id => !keep.has(id)) : (st.video_hide_during || [])) : []);
        ids.forEach(id => {
            const el = document.getElementById(id);
            if (el && !keep.has(id)) el.classList.toggle("vl-hidden", hide.has(id));
        });
    };

    // Fin d'une vidéo locale
    document.addEventListener("DOMContentLoaded", () => {
        const v = document.getElementById("localVideoPlayer");
        if (v) v.addEventListener("ended", () => window.notifyVideoEnded("file"));
    });
})();

// ===== Encart « 🎤 Paroles Spotify » (2.15.0) =====
// La régie capture la fenêtre de Spotify ; la scène demande l'image suivante à /spotify_frame.jpg?after=N
// (la régie attend une image plus récente, au plus 600 ms, sinon répond 204). Rien ne tourne quand l'encart est masqué.
(function () {
    // lyricsOn : la régie a des paroles à montrer (2.16.0 : sinon elle répond 204 avec X-Lyrics: 0)
    let want = false, looping = false, seq = 0, idle = 0, objUrl = null, lyricsOn = true;
    const sleep = (ms) => new Promise(r => setTimeout(r, ms));

    async function loop() {
        if (looping) return;
        looping = true;
        while (want) {
            try {
                const r = await fetch(`http://127.0.0.1:8765/spotify_frame.jpg?after=${seq}&t=${Date.now()}`, { cache: "no-store" });
                if (r.status === 200) {
                    const s = Number(r.headers.get("X-Seq") || 0);
                    const blob = await r.blob();
                    const img = document.getElementById("lyricsImg");
                    if (img) {
                        const old = objUrl;
                        objUrl = URL.createObjectURL(blob);
                        img.src = objUrl;
                        if (old) setTimeout(() => URL.revokeObjectURL(old), 2000);
                    }
                    if (s) seq = s;
                    idle = 0;
                    lyricsOn = true;
                    showIfReady();
                } else if (r.status === 204 && r.headers.get("X-Lyrics") === "0") {
                    // Pas de paroles (morceau sans paroles, vue fermée) : encart caché ; à la reprise,
                    // on redemande la dernière image
                    if (lyricsOn) { lyricsOn = false; seq = 0; showIfReady(); }
                } else if (r.status === 204) {
                    // Spotify n'envoie une image que quand l'affichage change. Après ~6 s sans rien,
                    // on redemande la dernière image (utile si la régie a redémarré et recompté depuis 1).
                    if (++idle >= 10) { seq = 0; idle = 0; }
                } else {
                    await sleep(1000);
                }
            } catch (e) {
                await sleep(1000);
            }
        }
        looping = false;
    }

    function showIfReady() {
        const w = document.getElementById("lyricsWidget");
        if (w) w.style.display = want && objUrl && lyricsOn ? "block" : "none";
    }

    window.updateSpotifyLyrics = function (st) {
        const w = document.getElementById("lyricsWidget");
        if (!w) return;
        want = !!st.spotify_lyrics_visible;
        const card = document.getElementById("lyricsCard");
        if (card) {
            card.style.opacity = Math.max(20, Math.min(100, st.spotify_lyrics_opacity ?? 100)) / 100;
            card.style.borderRadius = (st.spotify_lyrics_radius ?? 12) + "px";
        }
        if (want) loop();
        showIfReady();
    };
})();

// ===== Défilement du texte de l'annonce (bandeau ↔ ou générique ↕) =====
// La scène appelle window.annonceScrollApply(textEl, st) à chaque état reçu. Renvoie false si l'annonce
// ne défile pas (la scène écrit alors le texte elle-même), true si ce module s'occupe du texte.
// L'animation n'est reconstruite que si le texte, les réglages ou la taille de l'encart changent.
(function () {
    const SPEED = { horizontal: [0, 45, 90, 160], vertical: [0, 18, 32, 55] }; // pixels par seconde
    const HOLD_MS = 1500; // pause au début de chaque passage, le temps de lire
    const GAP_EM = 3;     // espace entre deux passages du bandeau

    const css = document.createElement("style");
    css.textContent = `
        #customBoxWidget.cb-scrolling.cb-fixed > .custom-box-card { height: 100%; box-sizing: border-box; overflow: hidden; }
        .cb-scroll-view { overflow: hidden; position: relative; }
        .cb-track { display: inline-block; white-space: nowrap; will-change: transform; }
        .cb-copy { display: inline-block; white-space: nowrap; }
        .cb-vtrack { white-space: pre-wrap; word-break: break-word; will-change: transform; }
    `;
    (document.head || document.documentElement).appendChild(css);

    let key = "";
    let anim = null;

    function stopAnim() {
        if (anim) { anim.cancel(); anim = null; }
    }

    function resetText(textEl) {
        stopAnim();
        textEl.classList.remove("cb-scroll-view");
        textEl.style.height = "";
        textEl.style.whiteSpace = "";
        key = "";
    }

    function animate(el, from, to, travelMs, holdStart, holdEnd) {
        const total = holdStart + travelMs + holdEnd;
        const frames = [{ transform: from, offset: 0 }];
        if (holdStart > 0) frames.push({ transform: from, offset: holdStart / total });
        frames.push({ transform: to, offset: (holdStart + travelMs) / total });
        if (holdEnd > 0) frames.push({ transform: to, offset: 1 });
        return el.animate(frames, { duration: total, iterations: Infinity, easing: "linear" });
    }

    window.annonceScrollApply = function (textEl, st) {
        const w = document.getElementById("customBoxWidget");
        const card = document.getElementById("customBoxCard");
        const mode = (st.custom_box_scroll === "horizontal" || st.custom_box_scroll === "vertical") ? st.custom_box_scroll : "";
        if (!mode || !w || !card) {
            if (w) w.classList.remove("cb-scrolling", "cb-fixed");
            if (textEl.classList.contains("cb-scroll-view")) resetText(textEl);
            return false;
        }

        const fixed = !!w.style.height; // hauteur choisie à la souris sur la scène
        w.classList.add("cb-scrolling");
        // Pas d'ajustement automatique (zoom) pendant le défilement : la police garde la taille choisie
        const zoom = textEl.parentElement;
        if (zoom && zoom.classList.contains("fit-zoom") && zoom.style.zoom) {
            zoom.style.zoom = "";
            w._fitKey = "";
            w.classList.remove("fit-on");
        }
        w.classList.toggle("cb-fixed", fixed);

        const text = st.custom_box_text || "";
        const speedIdx = Math.max(1, Math.min(3, st.custom_box_scroll_speed || 2));
        const onlyOverflow = st.custom_box_scroll_only_overflow !== false;
        const fontPx = st.custom_box_font_size || 20;
        const titleEl = document.getElementById("customBoxTitleEl");
        const titleH = titleEl && titleEl.style.display !== "none" ? titleEl.offsetHeight : 0;

        if (card.clientWidth === 0) { key = ""; return true; } // encart pas encore visible : on réessaiera
        const newKey = [mode, speedIdx, onlyOverflow, text, fontPx, st.custom_box_align, titleH,
            card.clientWidth, fixed ? card.clientHeight : 0].join("|");
        if (newKey === key) return true;

        stopAnim();
        textEl.classList.add("cb-scroll-view");
        textEl.textContent = "";

        if (mode === "horizontal") {
            textEl.style.height = "";
            textEl.style.whiteSpace = "nowrap";
            const line = text.split(/\r?\n/).map(s => s.trim()).filter(Boolean).join("   •   ");
            const track = document.createElement("div");
            track.className = "cb-track";
            const a = document.createElement("span");
            a.className = "cb-copy";
            a.textContent = line;
            track.appendChild(a);
            textEl.appendChild(track);
            const viewW = textEl.clientWidth;
            if (onlyOverflow && a.offsetWidth <= viewW) {
                key = newKey; // tient sur une ligne : texte fixe
                return true;
            }
            // Deux copies côte à côte : quand la 1re est sortie, la 2e est exactement à sa place (boucle sans saut)
            a.style.paddingRight = GAP_EM + "em";
            const b = a.cloneNode(true);
            track.appendChild(b);
            const dist = a.offsetWidth;
            const travel = dist / SPEED.horizontal[speedIdx] * 1000;
            anim = animate(track, "translateX(0px)", `translateX(${-dist}px)`, travel, HOLD_MS, 0);
        } else {
            textEl.style.whiteSpace = "";
            const inner = document.createElement("div");
            inner.className = "cb-vtrack";
            inner.textContent = text;
            textEl.appendChild(inner);
            // Hauteur visible : le reste de l'encart si sa hauteur est fixée, sinon 4 lignes
            let viewH;
            if (fixed) {
                const cs = getComputedStyle(card);
                viewH = card.clientHeight - parseFloat(cs.paddingTop) - parseFloat(cs.paddingBottom) - titleH
                    - (titleH ? parseFloat(getComputedStyle(titleEl).marginBottom) || 0 : 0);
            } else {
                viewH = Math.round(fontPx * 1.4 * 4);
            }
            viewH = Math.max(Math.round(fontPx * 1.4), Math.floor(viewH));
            const contentH = inner.offsetHeight;
            if (onlyOverflow && contentH <= viewH + 1) {
                textEl.style.height = fixed ? viewH + "px" : "";
                key = newKey; // tient dans l'encart : texte fixe
                return true;
            }
            textEl.style.height = viewH + "px";
            const v = SPEED.vertical[speedIdx];
            if (contentH > viewH + 1) {
                // Texte trop long : pause en haut, montée jusqu'à la fin, pause, puis retour en haut
                const dist = contentH - viewH;
                anim = animate(inner, "translateY(0px)", `translateY(${-dist}px)`, dist / v * 1000, HOLD_MS, HOLD_MS);
            } else {
                // Défilement forcé d'un texte court : il entre par le bas et sort par le haut
                const dist = contentH + viewH;
                anim = animate(inner, `translateY(${viewH}px)`, `translateY(${-contentH}px)`, dist / v * 1000, 0, 0);
            }
        }
        key = newKey;
        return true;
    };
})();

// ===== Encart « 📷 Webcam » (2.21.0) =====
// La page ouvre la caméra (jamais le micro) quand la régie allume la webcam, et l'éteint avec elle. Elle renvoie
// à la régie la liste des caméras et l'état (/webcam_status). La place demandée par la régie (`place_id`) est
// appliquée une fois, puis enregistrée avec le reste de la mise en page.
(function () {
    const css = document.createElement("style");
    css.textContent = `
        #webcamWidget { z-index: 5; left: 5%; top: 8%; width: 40%; }
        .webcam-card { width: 100%; aspect-ratio: 16 / 9; overflow: hidden; background: #0b0b12; box-sizing: border-box;
            border: var(--wc-border, 3px) solid var(--wc-color, #c084fc); border-radius: 14px; }
        .webcam-card video { display: block; width: 100%; height: 100%; object-fit: cover; pointer-events: none; }
        .webcam-card.mirror video { transform: scaleX(-1); }
        .webcam-card.vertical { aspect-ratio: 9 / 16; }
        .webcam-card.carre, .webcam-card.rond { aspect-ratio: 1; }
        .webcam-card.rond { border-radius: 50%; }
        .webcam-card.full { border: none; border-radius: 0; }
        #webcamWidget[style*="height"] .webcam-card { height: 100%; aspect-ratio: auto; }
    `;
    (document.head || document.documentElement).appendChild(css);

    let want = false, device = "", stream = null, opening = false, retryAt = 0, lastPlace = null, lastStatus = "";

    function post(msg) {
        fetch("http://127.0.0.1:8765/webcam_status", { method: "POST", body: JSON.stringify(msg) }).catch(() => {});
    }
    function status(s) { if (s !== lastStatus) { lastStatus = s; post({ status: s }); } }

    function close() {
        if (stream) { stream.getTracks().forEach(t => { t.onended = null; t.stop(); }); stream = null; }
        const v = document.getElementById("webcamVideo");
        if (v) v.srcObject = null;
    }

    async function cameras() {
        return (await navigator.mediaDevices.enumerateDevices()).filter(d => d.kind === "videoinput" && d.label);
    }

    async function open() {
        if (opening || stream || performance.now() < retryAt) return;
        opening = true;
        const wanted = device;
        try {
            try {
                const p = await navigator.permissions.query({ name: "camera" });
                if (p.state === "prompt") status("demande");
            } catch (e) {}
            const video = { width: { ideal: 1920 }, height: { ideal: 1080 }, frameRate: { ideal: 30 } };
            const found = (await cameras()).find(d => d.label === wanted);
            if (found) video.deviceId = { exact: found.deviceId };
            const s = await navigator.mediaDevices.getUserMedia({ video, audio: false });
            // Éteinte ou changée pendant l'ouverture
            if (!want || wanted !== device) { s.getTracks().forEach(t => t.stop()); return; }
            stream = s;
            s.getVideoTracks()[0].onended = () => { close(); retryAt = performance.now() + 2000; };
            const v = document.getElementById("webcamVideo");
            v.srcObject = s;
            v.play().catch(() => {});
            const list = await cameras();
            post({ devices: list.map(d => d.label) });
            status("ok");
            // Premier choix d'une caméra précise : les noms ne sont connus qu'après l'autorisation
            if (wanted && !found && list.some(d => d.label === wanted)) close();
        } catch (e) {
            retryAt = performance.now() + 5000;
            status((e && e.name) || "erreur");
        } finally {
            opening = false;
        }
    }

    function applyPlace(w, c) {
        const full = !!c.full;
        w.style.left = (full ? 0 : c.left).toFixed(2) + "%";
        w.style.top = (full ? 0 : c.top).toFixed(2) + "%";
        w.style.width = (full ? 100 : c.width).toFixed(2) + "%";
        w.style.height = full ? "100%" : "";
        // Enregistrer même si la webcam est éteinte (un encart caché n'a pas de taille)
        const d = w.style.display;
        w.style.display = "block";
        if (typeof saveLayout === "function") saveLayout();
        w.style.display = d;
    }

    window.updateWebcam = function (st) {
        const w = document.getElementById("webcamWidget"), card = document.getElementById("webcamCard");
        const c = st.webcam;
        if (!w || !card || !c) return;
        if (lastPlace === null) {
            lastPlace = c.place_id || 0;
            const fmt = typeof STAGE_FORMAT !== "undefined" ? STAGE_FORMAT : "";
            const known = ((st.stage_layouts || {})[fmt] || {}).webcamWidget;
            if (!known) {
                w.style.left = c.left + "%"; w.style.top = c.top + "%"; w.style.width = c.width + "%";
            }
        } else if ((c.place_id || 0) !== lastPlace) {
            lastPlace = c.place_id || 0;
            applyPlace(w, c);
        }
        card.className = "webcam-card " + (["vertical", "carre", "rond"].includes(c.shape) ? c.shape : "rect")
            + (c.mirror ? " mirror" : "") + (c.full ? " full" : "");
        card.style.setProperty("--wc-border", (c.border || 0) + "px");
        card.style.setProperty("--wc-color", /^#[0-9a-f]{6}$/i.test(c.border_color || "") ? c.border_color : "#c084fc");

        const wasOn = want;
        want = !!c.on;
        if ((c.device || "") !== device) { device = c.device || ""; close(); retryAt = 0; }
        if (want) {
            if (!wasOn) retryAt = 0;
            open();
        } else if (wasOn) {
            close();
            status("off");
        }
        w.style.display = want && stream ? "block" : "none";
    };
    window.addEventListener("pagehide", close);
})();
