# 📜 DOCUMENTATION TECHNIQUE — LIVE RÉGIE
**Version :** 2.2.2 (`rust_studio/Cargo.toml`, voir [CHANGELOG](../CHANGELOG.md)) • **Système :** Windows (x64) • **Langages :** Rust (régie egui 0.29) & HTML5/CSS3/ES6 (scènes) & Python (pont chat)
**Dernière mise à jour de la doc :** 06/11/2026 — alignée sur `rust_studio/src/main.rs`

> Ce document décrit le **fonctionnement interne**. Pour l'utilisation au quotidien, voir le [guide utilisateur](GUIDE_UTILISATEUR.md).

**Live Régie** est la régie compagnon de **TikTok LIVE Studio** (PC), développée pour le live « Et si… Briser le Silence ».

## 🗂️ 0. Carte du projet

| Chemin | Rôle |
| :--- | :--- |
| `rust_studio/src/main.rs` | Régie (egui), serveur HTTP local, état partagé, threads (audio, média, raccourcis, chrono, journal, tappeur) |
| `rust_studio/src/win_audio_media.rs` | WASAPI (VU-mètre), Windows Media Control (Spotify…), table des raccourcis `GLOBAL_HOTKEYS` |
| `rust_studio/src/music_box.rs` | Exe séparé `Musique_Live_TikTok` : fenêtre « musique en cours » capturée dans TikTok LIVE Studio |
| `rust_studio/build.rs` | Intègre l'icône et les métadonnées « Live Régie » dans les exe (`winresource`) |
| `stage_solution_b.html` / `stage_16_9.html` | Scènes 9:16 et 16:9 |
| `article_window.html` / `urgences_window.html` | Fenêtres dédiées presse et numéros d'urgence |
| `tiktok_chat_bridge.py` | Pont chat TikTok (TikTokLive 7.x), avec reconnexion automatique |
| `tools_python/scraper_article.py` | Extraction d'articles web (onglet Presse) |
| `tools/generer_logo.ps1` / `tools/creer_raccourci.ps1` | Génération du logo et du raccourci de lancement |
| `assets/` (`assets/logo/`) | Fonds de scène, tags, logo (`live_regie.ico`, `live_regie_256.png`, `live_regie_512.png`) |
| `Lancer_Studio_TikTok.bat` | Lanceur (relatif à son dossier ; ferme une instance orpheline puis démarre la régie) |
| `*.json` à la racine | Réglages : voir §14 |

---

## 🏗️ 1. Architecture Globale du Système

Le studio repose sur une architecture découplée, ultra-légère et résiliente, conçue pour minimiser la charge CPU/GPU pendant la diffusion en direct.

```mermaid
graph TD
    subgraph "Live Régie (Telecommande_Live_Rust.exe)"
        UI["Interface Régie egui"]
        HTTP["Serveur Local tiny_http<br>(127.0.0.1:8765, 8 threads)"]
        STATE["État Partagé en Mémoire<br>Arc<Mutex<FullLiveState>>"]
        WASAPI["Moteur Audio WASAPI<br>(Dual-Metering: Micro + Desktop)"]
        TAPPER["Moteur Auto-Tappeur<br>(PostMessageW uniquement)"]
        CONFIG["live_state.json + studio_preferences.json"]
    end

    subgraph "Logiciel de Stream (OBS Studio / TikTok Live Studio)"
        STAGE_9_16["Overlay Vertical 9:16<br>(stage_solution_b.html)"]
        STAGE_16_9["Overlay Paysage 16:9<br>(stage_16_9.html)"]
        ARTICLE_WIN["Fenêtre Dédiée Presse<br>(article_window.html)"]
        URGENCES_WIN["Fenêtre Numéros Urgences<br>(urgences_window.html)"]
    end

    subgraph "Sources Externes & Réseau"
        TIKTOK_API["Chat TikTok Live<br>(tiktok_chat_bridge.py / TikTokLive)"]
        SPOTIFY_API["Windows Media Control<br>(GSMTC / Spotify)"]
        YT_EMBED["YouTube no-cookie<br>(Lecteur Iframe)"]
    end

    WASAPI --> STATE
    SPOTIFY_API --> STATE
    TIKTOK_API -->|POST /chat_ingest| HTTP
    UI -->|Édition directe| STATE
    STATE -->|JSON /state| HTTP
    HTTP -->|polling 250 ms| STAGE_9_16
    HTTP -->|polling 250 ms| STAGE_16_9
    HTTP --> ARTICLE_WIN
    HTTP --> URGENCES_WIN
    CONFIG <-->|Lecture au démarrage / Écriture à chaque changement| STATE
    TAPPER -->|PostMessageW| TIKTOK_API
    YT_EMBED --> STAGE_9_16
    YT_EMBED --> STAGE_16_9
```

### Routes du serveur HTTP (`handle_http_request`)
| Route | Rôle |
| :--- | :--- |
| `GET /state` | État `FullLiveState` en JSON, **sans** `help_alerts` ni `journal` (privés) |
| `GET /stage` | Overlay 9:16 (`stage_solution_b.html`) |
| `GET /stage_16_9` | Overlay 16:9 (`stage_16_9.html`) |
| `GET /article` | Fenêtre Revue de presse (`article_window.html`) |
| `GET /urgences` | Fenêtre numéros d'urgence (`urgences_window.html`) |
| `GET /assets/...` | Images (PNG, WEBP, GIF, sinon `image/jpeg`) |
| `GET /video_stream` | Vidéo locale active, par blocs `206 Partial Content` |
| `GET /jingle_stream` | Fichier audio du jingle en cours. Joué par les pages de scène, qu'Edge ouvre avec `--autoplay-policy=no-user-gesture-required` (2.20.1 ; sans cette option, son bloqué jusqu'au premier clic). Tout déclenchement passe par `fire_jingle` ; un id absent de la bibliothèque (`sirene`, `airhorn`) est joué en synthé. Volume (2.20.2) : `jingleBus` (compresseur puis limite douce à 0,95), `SYNTH_BOOST` pour les sons synthétiques, `setMediaVolume` pour MP3 / vidéo, 0-200 % |
| `GET /audio` | Barres de son et morceau en cours (2.6.0) : `{peak, bands: [28 valeurs 0–1], active, track, boost}` (`boost` = `spectrum_boost_pct`, 2.6.1 : la scène affiche `bande^(100/boost)`) ; `track` change dès que le titre, l'artiste ou la lecture change, et la scène relit alors `/state` aussitôt |
| `GET /subs_data` | Sous-titres de la vidéo en cours `{id, cues: [[début_s, fin_s, texte], …]}` (hors de `/state`, lu 4 fois par seconde) |
| `GET /subs.js` | Script commun des sous-titres (`stage_subtitles.js`) chargé par les deux scènes |
| `POST /layout_save` | Mise en page d'une scène `{format, layout}` (format `9_16` ou `16_9`) (64 Ko max), stockée dans `stage_layouts` |
| `POST /chat_ingest` | Réception des événements du pont chat (`status`, `comment`, `gift`, `share`, `follow`) |

Tous les fichiers (overlays, images, JSON, `run_diag.log`) sont lus et écrits dans le **dossier du studio** (`get_app_dir()`). C'est le premier dossier contenant `stage_solution_b.html` parmi le dossier de l'exe et ses 3 parents, sinon le dossier courant. L'exe fonctionne donc où qu'il soit lancé, y compris depuis `rust_studio/target/release`.

La route `/assets/` refuse les chemins contenant `..`, `\` ou `:`, et sert PNG, JPEG, WEBP et GIF avec le bon type.

---

## 🎛️ 2. Structure des Onglets de la Régie

**Barre du haut** (`render_shield_bar` + `render_top_quick_bar`, toujours visible) :
- bouclier anti-raid ;
- nom et version (`env!("CARGO_PKG_VERSION")`) ;
- format 9:16 / 16:9 et mode mini ;
- **sélecteur unique des branches** (généré depuis `branches.json`) ;
- bascules urgences / TW / vidéo / jukebox.

**7 onglets** (`render_tab_selector`), rangés selon le moment d'utilisation. Chaque onglet est **composé de fonctions de section** ; la configuration est regroupée dans Réglages.

| Onglet | Fonction | Sections affichées |
| :--- | :--- | :--- |
| **🟢 En cours** (2.7.0) | `render_tab_en_cours` | Calculé à chaque image par `active_tools()` depuis `FullLiveState` : `shield_active`, `timer_active`, `emergency_visible`, `trigger_warning_visible`, `video_active`, `custom_box_visible`, `article.visible`, `pinned_visible`, `poll.active`, `like_goal.active`, `song_mode != "off"`, lecteur (`music_hud_visible` + morceau en lecture). Chrono, urgences, avertissement, vidéo et annonce réutilisent leurs fonctions `section_*` complètes ; les autres ont une carte (arrêter / `↗ Ouvrir l'outil` qui change `active_tab`). Le libellé de l'onglet affiche le nombre d'outils actifs |
| **🔴 Direct** | `render_tab_direct` | `render_debate_timer`, `section_branch_active`, `section_scene_texts`, `render_tab_soundboard` |
| **🖼️ Contenus** | `render_tab_contenus` | `section_video`, volet `render_tab_youtube` (préréglages), `section_annonce`, volet `render_tab_articles`, `section_music_detected` |
| **👥 Public** | `render_tab_public` | `render_tab_chat` (chat, épinglés, jukebox), `render_tab_sondages` (jauge, sondage) |
| **📝 Bilan** | `render_tab_bilan` | `render_help_alerts`, `render_journal_controls` |
| **📡 Stream** (2.8.0) | `stream_config::render_tab_stream` | Module `src/stream_config.rs`. `StreamConfig` est lu et écrit dans `stream_config.json` (ignoré par Git), **hors de `FullLiveState`** : les clés ne passent donc jamais par `live_state.json` ni par `/state`. Sections : TikTok LIVE Studio (chemin, détection, lancement avec la régie), plateformes (`StreamDestination` : plateforme, nom, serveur RTMP(S), clé masquée par `TextEdit::password`), image et son (source, mise en page, définition, i/s, débits, encodeur, micro / son du PC, débit d'envoi estimé), FFmpeg (chemin). Enregistrement à chaque modification. Diffusion : voir « Moteur de diffusion (2.9.0) » ci-dessous |
| **⚙️ Réglages** | `render_tab_reglages` | volets repliables : `render_branch_editor`, `render_stage_layout_controls`, Sécurité (`section_emergency_display` + `section_trigger_warning`), `render_thanks_controls`, `render_tab_preferences` (comptes, auto-tappeur) |

> **Plein cadre (2.12.0)** : `toggle_stage_fullscreen("16:9")` passe la scène au premier plan et vérifie qu'elle l'est bien avant d'envoyer F11 (plein écran d'Edge). Ensuite, `SetWindowPos(HWND_BOTTOM, SWP_NOACTIVATE)` la renvoie derrière les autres fenêtres, et le premier plan revient à la fenêtre d'avant. Enlever seulement la bordure Windows ne suffit pas : Edge dessine sa barre de titre dans la zone client (test : 1904×1094 avec la barre). En plein écran, la capture WGC donne exactement 1920×1080 et continue derrière les autres fenêtres, grâce à `--disable-features=CalculateNativeWinOcclusion`. L'état est lu par `is_window_fullscreen` (rectangle de la fenêtre ⊇ écran principal, `IsZoomed` faux), toutes les 1,5 s.
>
> **Chaînes YouTube (2.10.0, `src/yt_channels.rs`)** : bloc affiché dans Contenus par `section_yt_channels`.
> - Pour retrouver l'identifiant d'une chaîne (`resolve_channel_id`), la régie lit la page `youtube.com/@pseudo` (avec le cookie `SOCS=CAI`, le refus du bandeau de consentement européen) et y prend `"externalId":"UC…"`, ou le lien `channel/UC…`.
> - Les vidéos viennent du flux Atom `feeds/videos.xml?channel_id=` (15 dernières), lu avec `ureq` et `roxmltree`. Elles sont fusionnées avec celles déjà connues : 60 par chaîne au plus, triées par date.
> - Les requêtes tournent dans des fils d'arrière-plan, qui renvoient leurs résultats par une boîte (`inbox`) lue à chaque image. Au démarrage, les chaînes non actualisées depuis 30 min sont actualisées.
> - Les données sont rangées dans `youtube_chaines.json`, ignoré par Git. Les miniatures `i.ytimg.com/vi/<id>/mqdefault.jpg` sont chargées par le chargeur d'images d'egui_extras (`install_image_loaders`, ajouté en 2.10.0 : avant, aucune image ne s'affichait dans la régie).
> - Test réseau : `cargo test --release --bin Telecommande_Live_Rust yt_resolve -- --ignored --nocapture`.
>
> **Playlists YouTube (2.14.0, `src/yt_channels.rs`)** :
> - **Lecture des pages** : `fetch_page()` (cookie `SOCS=CAI` et en-tête de navigateur), puis `initial_data()` extrait le JSON `var ytInitialData = …;</script>`. `find_all()` y cherche les `lockupViewModel` :
>   - page `channel/<UC…>/playlists` → `fetch_channel_playlists()` : `contentType` `LOCKUP_CONTENT_TYPE_PLAYLIST` ou `…_PODCAST`. Garde `contentId` (id de playlist), titre, pastille de la miniature (« 12 vidéos ») et miniature. Environ 30 playlists, la première page de l'onglet ;
>   - page `playlist?list=<id>` → `fetch_playlist()` : `contentType` `LOCKUP_CONTENT_TYPE_VIDEO`. Garde l'id de la vidéo, son titre, sa chaîne (1re ligne de métadonnées) et sa durée (pastille). Environ 100 vidéos, sans pages suivantes. Le titre vient de `pageHeaderViewModel`, sinon de `og:title`.
> - Refusées avec un message clair : les Mix (`RD…`), `WL` et `LL` (privées), et une playlist sans vidéo lisible (privée ou lien faux).
> - `playlist_id_from()` reconnaît `list=` dans un lien de playlist ou de vidéo, ou un id `PL`/`OL`/`UU`/`FL` seul.
> - Données : `YtLibrary.playlists` (`YtPlaylist` : id, titre, chaîne d'origine, vidéos, date d'actualisation). La sélection vaut `pl:<id>` pour une playlist enregistrée, ou `__apercu` pour une playlist regardée sans l'enregistrer (`preview`, en mémoire seulement). Les listes des chaînes sont gardées en mémoire (`channel_playlists`), pas sur disque. `YtVideo.duration` a été ajouté (vide pour les vidéos de chaîne).
> - Interface : le bouton « 📃 Playlists de la chaîne » ouvre `render_channel_playlists()`, qui affiche « ✅ N playlists publiques » ou « ❌ aucune playlist publique ». Chaque playlist a ➕ Enregistrer / 👁 Voir, ou ✅ Enregistrée / 👁 Voir / 🗑️ Supprimer (avec confirmation). Les modifications passent par `Op` et `apply_op()` après l'affichage.
> - **Lecture enchaînée** (`main.rs`) : `YtAction::PlayPlaylist` crée `FullLiveState.yt_queue` (`YtQueue` : vidéos, ordre, position, `loop_all`, `shuffle`). Le mélange se fait par Fisher-Yates avec un xorshift, la vidéo choisie reste en tête.
>   - `/video_ended` : si la vidéo finie est celle de la playlist (`yt_queue_is_live`), `yt_queue_step(+1)` lance la suivante. À la fin, elle recommence en boucle, ou bien la playlist s'arrête et la vidéo quitte le live. Tout se passe dans le serveur HTTP, donc ça marche régie réduite.
>   - Une vidéo illisible (`onError` du lecteur, source `youtube-error`) fait passer à la suivante. Hors playlist, elle ne retire rien du live.
>   - Choisir une vidéo à la main (`YtAction::Play` / `Load`) arrête la playlist.
>   - La barre `yt_queue_bar()` (⏮ ⏭, ▶ Reprendre ici, 🔁, 🔀, ⏹) s'affiche dans le bloc des chaînes et dans 🟢 En cours.
> - **Scènes** : avec `yt_queue`, le lecteur est créé sans `loop` et avec `autoplay=1`, quels que soient les réglages YouTube. Dans `stage_subtitles.js` :
>   - la fin peut de nouveau être signalée à chaque nouvelle commande `video_cmd_id` ;
>   - une « fin » reçue moins de 4 s après un changement de vidéo est ignorée, car elle vient encore de l'ancien lecteur.
> - Test réseau : `cargo test --release --bin Telecommande_Live_Rust yt_playlists -- --ignored --nocapture`.
>
> **Outils d'automatisation (2.21.0)** : `live_tools.rs`.
> - Annonces automatiques : `auto_ann` (`gap_secs`, `show_secs`, `on`) et `SavedAnnonce.auto`. `auto_annonce_tick` (fil du chrono, toutes les 200 ms) affiche, retire et remet le contenu du cadre d'avant ; reprise à la main détectée par comparaison du contenu. `AutoRun` n'est jamais enregistré.
> - Conducteur : `conducteurs` (retiré de `/state`, comme les demandes d'aide). `jouer_etape`, `etape_suivante` (F7), `conducteur_tick` (vidéo après l'avertissement, numéros après la vidéo).
> - Webcam : `webcam` dans l'état, `webcamWidget` et `updateWebcam` dans les scènes (`getUserMedia`, vidéo seule). `place_id` fait appliquer la place demandée puis l'enregistre dans `stage_layouts`. Retour par `POST /webcam_status`. `on` remis à faux au démarrage (`on_startup`).
> - `Ducker` (`audio_mix.rs`) : volume des sources 🎵 baissé selon la crête du micro (descente 80 ms, maintien 0,8 s, remontée 0,7 s).
> - `Platform::TikTok` : serveur et clé saisis par l'utilisateur, capture `scene_9_16` en `vertical`.

> **Sources du son (2.20.0)** : `audio_mix.rs` remplace la capture du son du PC entier (WASAPI loopback) par une capture par programme (Windows 10 2004+, `ActivateAudioInterfaceAsync` + `VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK`, mode `INCLUDE_TARGET_PROCESS_TREE`, format imposé 48 kHz stéréo float avec `AUTOCONVERTPCM`). Micro capté au même format.
> - Groupes : `Procs` (instantané Toolhelp) remonte les parents jusqu'au bureau de Windows (`SHELLS` : explorer, svchost…), pour rattacher les processus annexes (`mediasdk_server.exe` → TikTok LIVE Studio). Tout ce qui descend de la régie forme le groupe `regie` (scènes Edge, jingles). `active_apps()` : sessions de son de la sortie par défaut (`IAudioSessionManager2`) et leur niveau (`IAudioMeterInformation`), relues 3 fois par seconde.
> - `StreamConfig.sound_sources` (`SoundSource` : case, volume 0-200 %, 🎵 musique, réglages d'office via `new_for`), `mic_volume` ; `StreamDestination.no_music`.
> - `spawn_mixer` : toutes les 2 s, ouvre les captures des programmes cochés (nouveaux processus compris) et ferme les autres ; toutes les 10 ms, mélange avec ~80 ms de retard volontaire (file de 350 ms au plus par source) et écrit 1 ou 2 sons (complet / sans musique) vers FFmpeg. Réglages lus en direct dans `StreamEngine.mix` (mis à jour par l'onglet).
> - FFmpeg : un `[iN:a]aresample` par son ; avec deux sons, chaque sortie `tee` reçoit le sien (`select=\'v:0,a:0\'` ou `a:1`).
> - Tests : `noms_et_reglages_d_office` ; `son_programme_reel` (`SON_PROGRAMME`) ; `multistream_local` avec un bip joué par un programme de test : faux YouTube -24 dB, faux Kick « sans musique » silencieux, aucune coupure.
>
> **Chats des plateformes (2.19.0)** : `ext_chat.rs`. `ExtChats::sync` (appelé à chaque image) lance, relance ou arrête un fil par plateforme selon `StreamConfig.ext_chat` (dans `stream_config.json`, privé). Chaque fil poste les messages à `/chat_ingest` avec `platform` : même traitement que TikTok (aide, filtre, déclencheurs, jukebox). `ChatCommentItem.platform` (vide = TikTok) donne la pastille ; l'alerte d'aide note « pseudo (plateforme) ».
> - Twitch : IRC officiel `irc.chat.twitch.tv:6667`, connexion anonyme `justinfanNNNN`, tags (`display-name`), PING/PONG, reconnexion progressive (2 s → 60 s).
> - YouTube : API officielle Data v3 avec la clé de l'utilisateur. `yt_target` lit adresse du direct / @pseudo / UC…. Direct d'une chaîne : `channels?forHandle` (1 unité) puis `search?eventType=live` (100 unités, toutes les 2 min, 30 min au plus) ; `videos?part=liveStreamingDetails` → `activeLiveChatId` ; `liveChat/messages` toutes les 10 s au moins (`pollingIntervalMillis`), la première page (messages d'avant) n'est pas reprise. Erreurs traduites (quota, clé, API non activée, direct terminé).
> - Kick : pas pris en charge (pas d'accès public officiel au chat ; son API publique refuse les programmes).
> - Tests : `noms_de_chaines`, `lit_une_ligne_twitch`, `lit_les_messages_youtube` ; essai réel `ext_chat_reel` (`EXT_CHAT_TWITCH`, n'envoie rien à la régie : 182 messages lus en 12 s sur une grosse chaîne).
>
> **Multistream (2.18.0)** : `live_destinations` diffuse toutes les cartes cochées et prêtes (serveur + clé), quelle que soit la plateforme. Une seule image encodée part vers toutes via le muxer `tee` (`[f=flv:onfail=ignore:flvflags=no_duration_filesize]url|…`) : une plateforme qui échoue n'arrête pas les autres.
> - Réglages communs, d'après les recommandations de Kick, Facebook et YouTube : H.264 `-profile:v high`, `-level 4.1` (4.2 au-delà de 30 i/s), débit constant, `-g` = 2 s et `-force_key_frames expr:gte(t,n_forced*2)` (une image clé toutes les 2 s, quel que soit l'encodeur), AAC 48 kHz stéréo.
> - `effective_bitrates` : débit vidéo et audio plafonnés par la plateforme cochée la plus exigeante (`Platform::max_video_kbps` : Kick 8 000, Facebook 9 000, Twitch 6 000 ; `max_audio_kbps` : Facebook 256, Twitch 160), avec l'explication affichée dans « Diffusion ».
> - Onglet : ligne « Diffuser sur » (cases des cartes, grisées si incomplètes) ; chaque carte affiche `Platform::advice()`.
> - Tests : `plusieurs_plateformes_et_debits` ; essai réel sur ce PC `multistream_local` (deux FFmpeg locaux jouent YouTube et Kick, `STREAM_TEST_DIR`, scène 16:9 sans son) : les deux reçoivent le même flux 1080p30 High, 8 000 kbit/s, images clés à 0, 2, 4, 6, 8 s.
>
> **Plateformes du Stream (2.17.1)** : `StreamDestination.remembered` garde, pour chaque carte, le nom, le serveur et la clé des autres plateformes déjà choisies. `switch_platform(from, to)` range ceux de `from` (s'ils ne sont pas vides) et remet ceux de `to` (sinon : serveur par défaut, clé vide). Ces entrées ne sont jamais diffusées (`live_destinations` ne lit que la plateforme choisie) ; elles restent dans `stream_config.json`, qui n'est jamais envoyé sur GitHub.
>
> **Recadrage automatique du Stream (2.17.0, `src/live_canvas.rs`, `StreamConfig.auto_crop`, vrai par défaut)** : TikTok LIVE Studio ne décrit pas son interface à Windows (UI Automation vide), on cherche donc l'aperçu du live sur une image.
> - `grab_window` (`stream_engine.rs`) : une image de toute la fenêtre, sans recadrage, en PNG sans perte (`-frames:v 1 -f image2pipe -c:v png`), 8 s au plus.
> - `find_live_canvas` : depuis le centre, toutes les colonnes unies (sur ±12 % de la hauteur) à gauche et à droite ; chaque paire de même couleur est essayée de l'intérieur vers l'extérieur (2.18.1 : un encart au fond uni dans la scène, le rond de la caméra ou la barre d'outils d'une source sélectionnée ne bloquent plus), et `frame_between` garde la première qui donne un cadre complet (2.19.1 : toute forme entre 9:16 et 16:9 à 4 % près, pour le mode « Invités multiples » presque carré) : puis première ligne unie de cette couleur en haut et en bas (sur les 60 % du milieu de la largeur). Affinage : un bord encore à 90 % de la couleur du fond est rentré, de 3 % au plus. Le cadre doit être 16:9 ou 9:16 (à 4 % près), sinon rien.
> - `effective_crop` : utilisé au lancement de la diffusion et à chaque aperçu, seulement si la source est TikTok LIVE Studio ; sinon, ou si rien n'est trouvé, le recadrage à la main (`crop_*`). Résultat dans `EngineShared.auto_crop_status` / `auto_crop`. Le recadrage ne change pas pendant une diffusion (il faudrait relancer FFmpeg).
> - Essais : `recadrage_reel` (vraie fenêtre) et `apercu_reel` (`LIVE_CANVAS_IMG=image`), tous deux `--ignored`.
>
> **Paroles Spotify (2.15.0, cadre automatique en 2.16.0, `src/spotify_capture.rs`)** : encart `lyricsWidget` qui montre les paroles affichées dans la fenêtre Spotify.
> - **Fenêtre** : `find_spotify_window()` parcourt les fenêtres visibles (`EnumWindows`) et garde celle dont le programme est `Spotify.exe` (`QueryFullProcessImageNameW`). Les très petites fenêtres sont écartées. Le titre de la fenêtre change à chaque morceau, d'où cette recherche par programme.
> - **Capture** : un fil de surveillance (`spawn_supervisor`, toutes les 400 ms) lance FFmpeg seulement quand `spotify_lyrics_visible` est vrai, et le relance si le recadrage change ou si FFmpeg s'arrête. Graphe : `gfxcapture=hwnd=…:max_framerate=10`, `hwdownload`, `crop` en ‰ de la fenêtre (cadre automatique, ou `spotify_crop_*` × 10 à la main, 0 à 95 %, toujours au moins 5 % de la fenêtre), `scale` à 960 px de large au plus, puis `-c:v mjpeg -q:v 4 -f mjpeg pipe:1`. En mode automatique, la capture n'est lancée qu'une fois les paroles trouvées.
> - **Cadre automatique (2.16.0, `spotify_auto_frame`, vrai par défaut)** : `spawn_frame_finder` lit l'arbre UI Automation de la fenêtre Spotify toutes les 1,5 s (COM en MTA, `IUIAutomation::RawViewWalker` : la vue simplifiée cache le bloc « Paroles » et sa zone qui défile ; environ 0,9 s par lecture). Chaque nœud garde sa zone réelle et sa zone visible (rognée par tous ses parents). `pick_lyrics_frame` compte les textes d'au moins 3 caractères pour leurs trois conteneurs au-dessus et garde celui qui en a le plus, s'il a au moins 8 lignes, 6 hauteurs différentes et 120 caractères (ce qui écarte le panneau des crédits et ses séparateurs « , »). Cadre = zone de toutes ses lignes + 16 px, réduite à la zone visible du conteneur, en ‰ de la fenêtre (`AUTO_FRAME`). Vue des paroles agrandie : Spotify y annonce ses lignes décalées en hauteur (zone visible vide) ; si les lignes font au moins 60 % de la largeur de la fenêtre, toute la fenêtre est prise, moins 12 ‰ de bordure (`FULL_WINDOW_BORDER`). Un écart de 12 ‰ au plus ne change rien (pas de redémarrage de FFmpeg pour rien). Si le bouton 🎤 de Spotify dit que le morceau n'a pas de paroles (`says_no_lyrics`), le cadre est effacé aussitôt ; si les paroles ne sont plus trouvées, il est gardé 4 s puis effacé. Sans cadre, la capture s'arrête (`on_air()` faux) et `/spotify_frame.jpg` répond tout de suite `204` avec `X-Lyrics: 0` (après 400 ms, pour ne pas faire tourner la scène à vide) : la scène cache l'encart jusqu'à la prochaine image. Les coordonnées UI Automation et la capture sont en pixels réels (la fenêtre de Spotify = `DWMWA_EXTENDED_FRAME_BOUNDS`).
> - Essai sur la vraie fenêtre : `cargo test --release --bin Telecommande_Live_Rust spotify_reel -- --ignored --nocapture`.
> - **Images** : `read_jpegs()` découpe la sortie aux marqueurs FF D8 / FF D9. La dernière image est gardée dans `LATEST`, avec un numéro, et un `Condvar` réveille les demandes en attente. Windows n'envoie une image que quand l'affichage change.
> - **Route** `/spotify_frame.jpg?after=N` : renvoie l'image suivante et l'en-tête `X-Seq` (exposé en CORS), après au plus 600 ms d'attente, sinon `204`. Les 8 fils HTTP supportent ces attentes.
> - **Fenêtre réduite** : aucune image n'arrive. La régie appelle `stream_engine::unminimize` (au plus une fois par seconde pendant la capture).
> - **Scènes** : `window.updateSpotifyLyrics(st)` dans `stage_subtitles.js` boucle sur la route tant que l'encart est voulu, et remplace l'`img` par un `blob:` URL. L'encart n'apparaît qu'après la première image. Après ~6 s sans image, il redemande depuis 0 (cas d'une régie redémarrée). `lyricsWidget` est dans `WIDGET_IDS` : mise en page enregistrée, et caché en « vidéo seule ».
> - **Régie** : `section_spotify_lyrics()` (Contenus, et 🟢 En cours via `ActiveTool::Paroles`) affiche l'état (`spotify_capture::status()`), un aperçu (`bytes://spotify_lyrics_apercu.jpg`, oublié à chaque nouvelle image), le recadrage, l'opacité et les coins.
>
> **Moteur de diffusion (2.9.0, `src/stream_engine.rs`)** : YouTube seulement pour l'instant (`live_destinations`).
> - **FFmpeg ≥ 8** est requis pour le filtre `gfxcapture` (Windows Graphics Capture). `detect_ffmpeg` cherche dans l'ordre : le dossier de la régie, le `PATH`, puis `imageio_ffmpeg` dans les dossiers Python. Il vérifie la présence de `gfxcapture` dans `-filters`.
> - **Image** : `gfxcapture=hwnd=…` (avec recadrage `crop_*`) → `hwdownload,format=bgra` → `scale` (garde les proportions) → `pad` → `setsar=1` → `fps` → `nv12`. La fenêtre est trouvée par `find_visible_window`, sur son titre exact et visible : TikTok LIVE Studio crée des fenêtres cachées du même nom, que WGC refuse (`0x80070057`). Une fenêtre réduite ne donne aucune image. `unminimize` essaie `ShowWindow(SW_SHOWNOACTIVATE)`, puis `WM_SYSCOMMAND/SC_RESTORE`, car TikTok LIVE Studio (Electron) ignore `ShowWindow` venant d'un autre processus. `tick()` refait cette vérification chaque seconde pendant la diffusion.
> - **Son** : un fil par source (loopback WASAPI de la sortie par défaut, micro par défaut). Chaque fil convertit en f32 stéréo à la fréquence du périphérique et l'envoie à FFmpeg par TCP local (`127.0.0.1:port`, FFmpeg se connecte). Les trous sont comblés par du silence calé sur l'horloge (le loopback ne fournit rien quand le PC est muet), et l'excès d'avance (> 0,5 s) est jeté. Les deux sources sont mixées par `amix` (`normalize=0`) puis `aresample=48000:async=1000`.
> - **Encodage** : `h264_amf` par défaut (`nvenc`, `qsv` et `libx264` au choix), CBR, GOP de 2 s, AAC. Sortie `flv` vers `serveur/clé` ; s'il y a plusieurs destinations, `tee` avec `onfail=ignore`.
> - **Arrêt** : « q » envoyé sur stdin, puis kill après 4 s. Les clés sont masquées (`••••`) dans le journal de FFmpeg affiché.
> - **Test local** sans Internet : `cargo test --release --bin Telecommande_Live_Rust live_local -- --ignored --nocapture`, avec `STREAM_TEST_OUT=<fichier.flv>`. Un FFmpeg en `-listen 1` joue le rôle de YouTube.
>
> ℹ️ Fenêtre étroite (2.7.1) : toutes les rangées utilisent `ui.horizontal_wrapped`, et les anciens blocs `right_to_left` passent par `inline()`, qui ajoute les widgets à la suite dans la rangée. Onglets, boutons rapides et branches calculent combien de boutons tiennent par ligne : 6 ou 3 pour les onglets et les boutons rapides, 4 ou 2 pour les branches.
> ℹ️ En 2.2.0, les anciens onglets Régie et Bannières ont été découpés en fonctions `section_*` (code déplacé tel quel). L'encart d'annonce, qui existait en double, a été supprimé de l'ancien onglet Régie.
> Barre du haut : voyant **● / ○ Chat** (`chat_status` contient « 🟢 ») et badge **🆘 N** (demandes non traitées, clic → Bilan).
> Bouton **🚀 Lancer TikTok Studio / 🎬 TikTok Studio** (2.8.0) : `stream_config::launch_or_focus_tiktok_studio`. Si une fenêtre de titre exact « TikTok LIVE Studio » existe (`FindWindowW`, vérifié toutes les 1,5 s), elle est réaffichée et passée au premier plan. Sinon, la régie lance le chemin choisi dans l'onglet Stream, puis le `TikTok LIVE Studio Launcher.exe` détecté dans Program Files, puis le raccourci du menu Démarrer. Les onglets passent à 7 par ligne si chacun a au moins 100 px, sinon 4 + 3.
> La configuration du bot et celle des numéros d'urgence s'ouvrent dans des fenêtres séparées (`bot_config.json`, `emergency_numbers.json`).

---

## 🎛️ 3. Branches Configurables (`branches.json`)

Chaque branche du live est entièrement configurable, sans recompilation. La configuration est stockée dans `branches.json` (struct `BranchConfig`), puis copiée dans `FullLiveState.branches`, que les scènes reçoivent via `/state`.

| Champ | Rôle |
| :--- | :--- |
| `id` | Identifiant interne (généré pour les nouvelles branches : `branche5`…) |
| `label` | Texte du bouton dans la régie, emoji compris |
| `color` / `accent` | Couleur principale (bouton et scènes) et couleur d'accent claire, au format `#rrggbb` |
| `tag` | Étiquette en bas de scène |
| `scene_title` | Titre d'en-tête de la scène |
| `topic` / `sub` | Sujet et sous-titre par défaut, appliqués à chaque bascule sur la branche |
| `box_mode` | Mode du bandeau : `combine`, `musique` ou `sujet` |
| `auto_emergency` | Affiche (ou masque) automatiquement les numéros d'urgence quand on passe sur cette branche |
| `bg_9_16` / `bg_16_9` | Fonds d'écran vertical et paysage |

* **Premier lancement** : si `branches.json` n'existe pas, il est créé avec les 4 branches historiques (VSS, Politique, Musique, Chill). Les fonds déjà choisis dans l'ancien gestionnaire à 8 décors (`custom_backgrounds`) sont repris.
* **Sélecteur unique** : la rangée de boutons en haut de la régie (et la version compacte du mode mini) est générée depuis la config, avec la couleur de chaque branche.
  * Les **3 premières** branches ont les raccourcis **F9, F10, F11** ; **F12** reste la vidéo.
  * Le bloc « BRANCHE ACTIVE » de l'onglet Direct ne sélectionne pas de branche. Il propose « ↺ Remettre les textes par défaut » et « 💾 Garder les textes actuels comme défaut ».
* **Éditeur** (onglet **⚙️ Réglages**, volet « 🎛️ Branches du live ») :
  * pour chaque branche : nom, deux couleurs, étiquette, titre, sujet, sous-titre, mode, urgences et deux fonds ;
  * boutons **⬆ Monter** (l'ordre décide des raccourcis F9 à F11), **🗑 Supprimer**, **➕ Ajouter une branche** et **🔄 Rétablir les 4 branches d'origine** ;
  * les modifications restent en **brouillon** jusqu'à **💾 Enregistrer** (ou **Annuler**).
* **Fonds** : l'image choisie est copiée dans `assets/custom_bg_{id}_{9_16|16_9}.{ext}` et référencée en `/assets/…?v={horodatage}`, ce qui force le rechargement dans OBS.
* **Scènes** : `branchCfg(st, br)` lit la config de la branche dans `st.branches`.
  * Si la branche n'y est pas, la scène se rabat sur les valeurs historiques (`BRANCH_CONFIG`) et sur les anciens `custom_backgrounds`.
  * Couleurs, étiquette et fond sont réappliqués au changement de branche **et** quand la config de la branche affichée est modifiée.

---

## 🎙️ 4. Architecture Audio WASAPI Dual-Metering

Implémentée dans `rust_studio/src/win_audio_media.rs` via `IAudioMeterInformation` :

* **`eRender`** (sortie casque / haut-parleurs) : musique Spotify, vidéos YouTube, sons Windows, alertes.
* **`eCapture`** (micro du streamer) avec un gain de `x1.4`.
* **Calcul de crête** :
  $$\text{Peak} = \max\left(\text{Peak}_{\text{Render}}, \, \min(1.4 \times \text{Peak}_{\text{Capture}},\, 1)\right)$$
* **Cadence** : thread dédié, mesure toutes les 25 ms, `audio_peak` publié dans l'état partagé toutes les 50 ms. L'interface n'est jamais bloquée.

### Spectre réel des barres de son (2.6.0)

Implémenté dans `rust_studio/src/audio_spectrum.rs` (lancé par `audio_spectrum::spawn_spectrum_thread()` dans `main()`) :

* **Capture** : `IAudioClient` en mode partagé avec `AUDCLNT_STREAMFLAGS_LOOPBACK` sur la sortie par défaut (`eRender`), tampon de 20 ms. Formats acceptés : flottant 32 bits, entier 16 ou 32 bits (`WAVEFORMATEX` ou `WAVEFORMATEXTENSIBLE`). Canaux mélangés en mono.
* **Reconnexion** : l'identifiant de la sortie par défaut est comparé toutes les 2 s ; s'il change (casque branché…) ou si la capture échoue, la session est recréée 1,5 s plus tard.
* **Analyse** : FFT radix-2 de 2048 points (fenêtre de Hann) toutes les ~30 ms, 28 bandes logarithmiques de 40 Hz à 16 kHz, relèvement progressif des aigus, échelle en dB sur 54 dB.
* **Gain automatique** : la référence suit la bande la plus forte récente (montée immédiate, descente d'environ 2 dB/s, bornée entre −52 et −8 dB), pour des barres vivantes même à faible volume.
* **Lissage** : montée immédiate, descente progressive (×0,82 par calcul) ; sans son depuis 250 ms, les barres retombent (×0,80).
* **Diffusion** : route `GET /audio` (voir section 2). Les scènes l'interrogent toutes les 33 ms ; quand `active` est faux (rien ne sort du PC, voix au micro seulement) ou que la route ne répond pas, elles reviennent à l'ancienne animation pilotée par `audio_peak`.
* **Test manuel** : `cargo test --release --bin Telecommande_Live_Rust -- --ignored capture_reelle --nocapture` capture 3 s de la vraie sortie audio et affiche le maximum par bande.

---

## 📺 5. Module d'Intégration YouTube

Le lecteur YouTube des overlays (`stage_solution_b.html` et `stage_16_9.html`) :

* **Domaine** : `https://www.youtube-nocookie.com/embed/{id}`.
* **Paramètres** pilotés depuis la régie (`video_yt_autoplay`, `video_yt_loop`, `video_yt_controls`, `video_yt_mute`) :
  * `autoplay=1`, `loop=1&playlist={id}`, `controls=0|1`, `mute=0|1`, `modestbranding=1&rel=0`.
* **Filtre « Anti-détection »** (`video_anti_detect`) : couche CSS de recadrage/zoom (`#antiDetectOverlay`).

> ⚠️ Diffuser une vidéo dont on n'a pas les droits reste une infraction aux règles TikTok, que le filtre soit actif ou non.

* **Commandes** (`video_cmd_action` : lecture / pause, ±10 s, recommencer) : pour une vidéo YouTube, elles sont envoyées à l'iframe par `postMessage` (`{"event":"command","func":"pauseVideo"|"playVideo"|"seekTo"}`) ; pour un fichier, au `<video>`.

### Sous-titres des vidéos (2.4.0)

* **État** (`FullLiveState`) :
  * `video_display_mode` : `video` (vidéo seule), `video_subs` (vidéo + encart des sous-titres), `audio_subs` (son + sous-titres : `#videoWidget.audio-only` passe en `opacity: 0`, la vidéo continue de jouer) ;
  * `subtitles_lang` (« fr », ou « fr,en » par ordre de préférence), `subtitles_scale_pct` (50 à 250 %) ;
  * `subtitles_id` : incrémenté à chaque chargement, les scènes relisent alors `/subs_data` ;
  * `subtitle_cues` et `subtitles_status` (témoin de la régie) sont en `#[serde(skip)]` : ni dans `/state`, ni dans `live_state.json`.
* **Chargement** (`spawn_subtitles_watcher`, tâche de fond, toutes les 0,8 s) : dès que la vidéo choisie change (clé `yt:<id>|<langues>` ou `file:<chemin>`, calculée par `subtitles_source()`), les sous-titres sont cherchés, même si la vidéo n'est pas encore affichée, pour que le témoin renseigne avant la diffusion. Un résultat arrivé après un nouveau changement de vidéo est ignoré.
  * **YouTube** : `tools_python/youtube_subtitles.py <id> <langues>` (module `youtube-transcript-api`, sans clé Google). Ordre : manuels dans une langue préférée, automatiques dans une langue préférée, traduction automatique YouTube (souvent refusée : `IpBlocked`), puis automatiques dans la langue parlée, anglais, autres. Les chevauchements des sous-titres automatiques sont supprimés (fin ramenée au début de la ligne suivante).
  * **Langue non obtenue** (2.5.1) : si le résultat n'est pas dans une langue préférée, le script essaie Google Traduction. Depuis 2.5.2 : d'abord l'adresse publique `translate.googleapis.com/translate_a/single?client=gtx` (bibliothèque standard, POST, paquets de ~3 000 caractères, une ligne par sous-titre ; si Google fusionne des lignes, le paquet est coupé en deux et retraduit, au plus 4 niveaux), puis en repli le module facultatif `deep-translator` (paquets de ~4 500 caractères, abandon si le nombre de lignes change). Sinon il renvoie un champ `warning` : la régie affiche ⚠️, garde ces sous-titres et réessaie toutes les `SUBTITLES_RETRY_SECS` (300 s), sans effacer l'affichage. Même chose après un refus (❌).
  * **Cache** : tout résultat dans la bonne langue est écrit dans `cache_sous_titres/<id>_<langue>.json` (ignoré par Git) et relu en priorité.
  * **🔄 Recharger** incrémente `subtitles_reload` (en mémoire seulement), qui fait partie de la clé.
  * **Fichiers** : `<nom>.srt`, `<nom>.vtt`, `<nom>.fr.srt` ou `<nom>.fr.vtt` à côté de la vidéo, lus par `parse_srt_vtt()` (UTF-8 avec ou sans BOM, sinon Windows-1252 ; balises `<i>`, `{\an8}`… retirées ; tests `subtitle_tests`).
* **Scènes** (`stage_subtitles.js`, chargé par `/subs.js`) :
  * injecte le style de `#subtitleWidget` (déplaçable et étirable, enregistré dans la mise en page) ; la taille du texte suit la largeur de l'encart (`3.4cqw × --subs-scale`) ;
  * position de lecture : `localVideoPlayer.currentTime`, ou pour YouTube les messages `infoDelivery` (`currentTime`, `playerState`) de l'iframe, obtenus en lui envoyant `{"event":"listening"}` (renvoyé tant qu'aucun message n'arrive depuis 3 s) et extrapolés entre deux messages ;
  * affichage toutes les 120 ms, recherche dichotomique de la ligne ; entre deux phrases l'encart s'efface (`.idle`), sauf en mode `audio_subs` où « 🔊 En écoute : titre » reste affiché ;
  * expose `ytCommand()`, `ytIsPlaying()`, `ytCurrentTime()` aux scènes ;
  * **disposition pendant la vidéo (2.10.0)** : `updateVideoLayout(st)` est appelé depuis `updateSubtitles`.
    * Au début de la vidéo (`video_active` passe à vrai, si `video_auto_layout`), il photographie le style en ligne (`left/top/width/height/bottom/right`) de chaque encart de `WIDGET_IDS`, puis applique `stage_layouts["<format>_video"]`, ou à défaut la vidéo en grand.
    * À la fin, il remet la photographie telle quelle.
    * Pendant la vidéo, `saveLayout()` de la scène délègue à `saveVideoLayout()`, qui envoie `/layout_save` avec le format `16_9_video` ou `9_16_video` ; la disposition normale n'est pas touchée.
    * `video_layout_reset_id` remet la disposition par défaut pendant la vidéo.
    * `video_hide_during` ajoute la classe `.vl-hidden` (`visibility: hidden`) aux encarts cochés, et seulement pendant la vidéo.
    * Depuis 2.11.0, `video_solo` (vrai par défaut) cache tout `WIDGET_IDS` sauf `videoWidget` et `subtitleWidget`, ainsi que `VL_EXTRA_IDS` (`thanksBubble`, `debateTimer`, `jingleVideoOverlay`). `shieldOverlay` n'est jamais caché.
  * **pause (2.11.0)** : commandes `pause` et `resume` (`video_cmd_action`), qui deviennent `pauseVideo`/`playVideo` dans l'iframe, ou `pause()`/`play()` pour le lecteur local. La régie retient la vidéo mise en pause (`video_paused_for`, clé `yt:`/`file:`) pour afficher Pause ou Reprendre. Le bouton « ⏯️ Play / Pause » passe par la même fonction.
  * **fin de vidéo** : état YouTube 0 (`onStateChange` ou `infoDelivery.playerState`), ou évènement `ended` du lecteur local. `notifyVideoEnded` envoie une seule fois par vidéo `POST /video_ended {key}`, avec `key` = `yt:<id>` ou `file:<chemin>`, et rien en boucle. La régie ne retire la vidéo (`video_active = false`) que si `video_stop_at_end` est vrai et que `key` correspond à la vidéo encore à l'antenne : les deux scènes peuvent envoyer la même fin sans effet de bord ;
  * gère aussi, via `applySceneBars()`, l'affichage du lecteur musique (`#musicWidget`, état `music_hud_visible`) et de la barre du bas (`#footerWidget`, `footer_visible`), boutons « Lecteur » et « Barre » de la régie (2.5.0). Ils ne sont réappliqués que quand la régie change d'avis (ou après `resetWidgetPositions()` via `resetSceneBars()`), pour laisser marcher le bouton « Barre Bas » de la scène.

---

## ⌨️ 6. Raccourcis Clavier Globaux

Ils marchent même quand la régie est réduite ou n'a pas le focus.

| Touche | Action |
| :--- | :--- |
| **F1** | Jingle « alerte » (sirène) |
| **F2** | Épingle la dernière **question** du chat, ou retire l'épingle si une est affichée (inactif pendant le bouclier) |
| **F3** | Affiche / masque les numéros d'urgence |
| **F4** | Affiche / masque l'encart d'annonce libre (`custom_box_visible`) |
| **F6** | Affiche / masque l'encart « 🎤 Paroles Spotify » (`spotify_lyrics_visible`) |
| **F7** | Étape suivante du conducteur (`etape_suivante`) |
| **Ctrl + Maj + 1…9** | Jingles 1 à 9 de la bibliothèque |
| **Maj+F1 … Maj+F5** | Affiche / retire l'annonce 1 à 5 de `saved_annonces` (actions `annonce1` … `annonce5`, `toggle_saved_annonce`) |
| **F8** | Bouclier anti-raid |
| **F9 / F10 / F11** | 1re / 2e / 3e branche de `branches.json` (ordre réglable dans Réglages → Branches du live) |
| **F12** | Affiche / masque la vidéo |

* **Implémentation** : la table `GLOBAL_HOTKEYS` (`win_audio_media.rs`) associe chaque touche à son action. La table `SHIFT_HOTKEYS` sert quand **Maj** est enfoncée : F1–F5 choisissent alors une annonce, et les actions F1–F4 normales ne partent pas.
* Un thread dédié lit l'état des touches (`GetAsyncKeyState`) **toutes les 30 ms**, hors de l'interface.
* Une action est déclenchée **une seule fois par appui**, même si la touche reste enfoncée.
* Les actions sont exécutées par `apply_hotkey()` directement sur l'état partagé.

---

## 🛡️ 7. Bouclier Anti-Raid

* **Activation** : bouton rouge en haut de la régie, visible dans tous les onglets et en mode mini, ou **touche F8** (raccourci global, actif même quand la régie n'a pas le focus).
* **État** : `shield_active` et `shield_text` dans `FullLiveState`. Les deux champs sont marqués `#[serde(default)]`, donc les anciennes sauvegardes restent compatibles. Le bouclier est conservé en cas de redémarrage.
* **Effets côté régie (`/chat_ingest`)** :
  * les commentaires continuent d'arriver dans la liste de la régie, pour la modération ;
  * les déclencheurs `jingle` et `pin`, ainsi que l'épinglage automatique des questions, sont **gelés** ;
  * le déclencheur `emergency` reste actif.
* **Effets côté scènes** (`stage_solution_b.html` et `stage_16_9.html`) :
  * un écran plein cadre opaque (`#shieldOverlay`) masque tout le contenu ;
  * il affiche le message (`shield_text`, ou par défaut « Pause modération — Débat en cours de régulation ») et les 3 premiers numéros d'aide actifs ;
  * le commentaire épinglé est masqué.

---

## ⏱️ 8. Chrono de Débat

* **Commandes** : un bloc en tête de l'onglet **🔴 Direct**, avec :
  * un nom d'intervenant·e (`timer_label`) ;
  * les préréglages `▶ 1 min`, `▶ 3 min`, `▶ 5 min` ;
  * les boutons `+30 s`, `⏸ Pause` / `▶ Reprendre` et `⏹ Stop` ;
  * le temps restant affiché en direct.
* **État** (`#[serde(default)]`) : `timer_active`, `timer_running`, `timer_total_secs`, `timer_end_ts` (heure de fin, epoch s), `timer_remaining_secs` (figé en pause), `timer_gong_done`.
* **Thread dédié** (toutes les 200 ms) :
  * à 0, il déclenche le jingle synthé `gong` via le mécanisme `jingle_cmd_id` existant ;
  * 8 s après la fin, il masque le chrono.
* **Scènes** :
  * pastille `#debateTimer` en haut au centre, avec le nom, le décompte `mm:ss` et une barre de progression ;
  * jaune par défaut, orange à 30 s, rouge clignotant à 15 s, puis « ⏰ TEMPS ÉCOULÉ » à 0 ;
  * la pastille calcule le temps restant elle-même à partir de `timer_end_ts`, toutes les 200 ms, pour un décompte fluide ;
  * elle est masquée quand le bouclier est actif.

---

## 📝 9. Journal du Live

* **Ce qui est noté** :
  * des compteurs (`journal.comments`, `gifts` en nombre total de cadeaux, `shares`, `follows`), incrémentés à la réception dans `/chat_ingest` ;
  * une chronologie horodatée, tenue par **un seul thread observateur** : toutes les 500 ms, il compare l'état à la photo précédente et note les changements de branche, l'activation et la levée du bouclier, les lancements de chrono, les messages épinglés, le lancement et la fin des sondages (avec les votes) et les nouvelles demandes d'aide.
  * Une épingle affichée moins de 500 ms peut ne pas être notée.
* **Régie** : bloc « 📝 JOURNAL DU LIVE » dans l'onglet **📝 Bilan**.
  * Il affiche l'heure de début et les chiffres en cours.
  * Le bouton **🏁 Terminer le live & enregistrer le journal** écrit `journaux/live_AAAA-MM-JJ_HHhMM.md` puis repart sur un journal vierge.
  * Le bouton **📂 Dossier** ouvre le dossier des journaux.
* **Contenu du fichier** :
  * début, fin et durée ;
  * un tableau des chiffres ;
  * la chronologie ;
  * le dernier sondage ;
  * la liste des demandes d'aide **de ce live**, avec leur statut traité / à traiter.
* **Confidentialité** :
  * le journal est retiré de `/state`, comme les demandes d'aide ;
  * le dossier `journaux/` est exclu de Git (`.gitignore`), puisqu'il contient les demandes d'aide.

---

## 🆘 10. File Privée des Demandes d'Aide

* **Détection** : tout commentaire contenant un mot-clé d'un déclencheur `emergency` actif (`bot_config.json`, par exemple « aide, urgence, 119, 3919 ») est ajouté à `help_alerts` avec l'heure locale, le pseudo, le @handle et le texte.
* **Avant le filtre anti-insultes** : un message d'aide qui contient une insulte est masqué du chat, mais il est quand même noté, et il affiche quand même les numéros d'urgence.
* **Régie** : bloc repliable « 🆘 DEMANDES D'AIDE — N à traiter » dans l'onglet **📝 Bilan**, et badge **🆘 N** dans la barre du haut.
  * Il s'ouvre automatiquement s'il reste des demandes à traiter.
  * Pour chaque demande : un bouton 📋 pour copier le pseudo et un bouton ✅ Traité / ↩ À traiter.
  * Un bouton efface les demandes traitées.
* **Confidentialité** :
  * la file n'est **jamais** affichée sur les scènes ;
  * elle est **retirée de la réponse `/state`**, qui envoie `Access-Control-Allow-Origin: *` et serait sinon lisible par n'importe quelle page web ouverte sur la machine ;
  * elle n'est conservée que dans `live_state.json` et `studio_preferences.json`, deux fichiers exclus de Git.
* **Limite** : les 200 dernières demandes.

---

## 🔌 11. Pont Chat TikTok & Reconnexion Automatique

* **Lancement** : depuis la régie, avec `python <dossier du studio>/tiktok_chat_bridge.py <pseudo>`.
  * Le pont est lancé dans le dossier du studio, sans fenêtre.
  * La régie garde la main sur le processus : un nouveau clic sur « Connecter » **arrête l'ancien pont** avant d'en lancer un neuf, ce qui évite les commentaires en double.
  * La fermeture de la régie arrête aussi le pont.
  * **Au démarrage**, la régie relance le pont si `chat_handle` n'est pas vide (connexion automatique). Le voyant « ○ Chat » de la barre du haut est cliquable et relance aussi le pont.
  * **Pont orphelin** (régie plantée) : le PID du pont est écrit dans `chat_bridge.pid`. `kill_orphan_chat_bridge()` l'arrête avant tout nouveau lancement, uniquement si `tasklist` le désigne comme un processus Python (un PID peut être réutilisé).
* **Reconnexion** : à chaque tentative, le pont crée un client TikTokLive neuf.

| Situation | Comportement |
| :--- | :--- |
| Live ou réseau coupé | Nouvelle tentative après 5, 10, 20, 40, puis 60 s. Une connexion qui a tenu remet le délai à 5 s. |
| Compte pas (encore) en live | Nouvelle vérification toutes les 30 s (n'augmente pas le délai réseau) |
| Pseudo introuvable (`UserNotFoundError`) | Arrêt, avec un message dans la régie |
| Régie injoignable pendant 90 s | Arrêt du pont (évite les processus orphelins) |

* **Suivi** : le décompte « nouvelle tentative dans N s » s'affiche dans le statut du chat de la régie.

---

## 💜 12. Remerciements Automatiques (Cadeaux, Partages, Follows)

* **Pont chat** (`tiktok_chat_bridge.py`, TikTokLive 7.x) : il envoie à `POST /chat_ingest` des événements :
  * `gift` (`gift`, `count`) : un cadeau en série n'est envoyé qu'une fois, à la fin de la série (`event.streaking`), avec le total `repeat_count` ;
  * `share` et `follow`.
* **Régie** : bloc « 💜 Remerciements auto » dans **⚙️ Réglages** (volet Remerciements automatiques), avec une case d'activation (`thanks_enabled`, activée par défaut) et un bouton « 👁 Aperçu » qui envoie un faux cadeau.
* **État** : `thanks_seq` (compteur) et `thanks_queue` (les 20 derniers `ThanksItem`). Rien n'est ajouté pendant le bouclier anti-raid.
* **Scènes** :
  * une bulle `#thanksBubble` en bas à droite affiche « 💜 Merci @x pour 5 × Rose ! », « 🔁 Merci @x pour le partage ! » ou « ➕ Bienvenue @x, merci pour le follow ! » ;
  * les remerciements passent un par un, 3,5 s chacun, avec au plus 6 en attente (les plus anciens sont abandonnés en cas de rafale) ;
  * seuls les remerciements arrivés après l'ouverture de la scène sont joués, donc rien n'est rejoué quand OBS recharge la source ;
  * les pseudos sont insérés comme du texte brut, donc un pseudo contenant du HTML ne peut pas s'exécuter.

---

## 👆 13. Spécification Technique de l'Auto-Tappeur

Configuration : `FullLiveState.tapper_config` (struct `TapperConfig`).

| Champ | Défaut | Rôle |
| :--- | :--- | :--- |
| `enabled` | `false` | Active la boucle |
| `mode` | `"post_message"` | `post_message` ou `webview` |
| `clicks_per_second` | `4` | Curseur 1 à 12 dans l'interface (borné à 15 en interne) |
| `jitter_enabled` | — | Dispersion du point de clic et de l'intervalle |
| `random_pauses` | — | Pause périodique |
| `target_window_title` | `"TikTok"` | Fenêtre ciblée (titre exact, sinon sous-chaîne) |

### Mode `post_message` (seul mode réellement implémenté)
* Envoie `WM_LBUTTONDOWN` puis, 20 ms plus tard, `WM_LBUTTONUP` au **centre** de la zone client de la fenêtre cible, via `PostMessageW`.
* Le curseur de la souris n'est pas déplacé.

### Mode `webview`
* **Non implémenté.** Il n'existe aucune intégration WebView2 dans le code. Dans ce mode, la boucle reste en attente : aucun clic, aucun comptage.

### Comportement de la boucle
1. **Intervalle** : `1000 / clicks_per_second` ms, plus `0 à 36 ms` si le jitter est actif.
2. **Jitter spatial** : ±5 px en X et en Y autour du centre.
3. **Pause** : 2,4 s tous les 75 tapotements, si `random_pauses` est actif. La pause n'est pas aléatoire.
4. **Jauge de likes** : tous les 5 tapotements **réellement envoyés**, `like_goal.current_likes` augmente de 5. Si la fenêtre cible est introuvable, rien n'est compté et la boucle réessaie toutes les 500 ms.

> ⚠️ **Risque compte** : l'automatisation de tapotements pour gonfler l'engagement est contraire aux règles de TikTok. Elle peut entraîner une restriction du live ou du compte.

---

## 💾 14. Persistance & Fichiers de Configuration

### `live_state.json` et `studio_preferences.json`
* `save_state_json()` dépose l'état complet (`FullLiveState`) en mémoire. Un thread d'arrière-plan l'écrit **au plus une fois par seconde**, et seulement s'il a changé, dans `live_state.json` et `studio_preferences.json` du dossier du studio.
* À la fermeture de la régie (`on_exit`), la dernière sauvegarde en attente est écrite immédiatement. Depuis 2.7.3, `close_regie_windows()` envoie aussi `WM_CLOSE` aux fenêtres ouvertes par la régie : scènes, presse, urgences et boîte à musique. Elles sont reconnues à leur titre **exact** (`REGIE_WINDOW_TITLES`). Un onglet ordinaire de navigateur garde un suffixe (« - Google Chrome »), il n'est donc jamais fermé.
* Les deux fichiers sont des copies identiques. Il n'existe pas de format de préférences séparé.
* **Au démarrage** (`load_preferences`) : lecture de `studio_preferences.json`, sinon de `live_state.json`. Seuls ces champs sont restaurés :
  * `branch`, `custom_topic`, `custom_sub` ;
  * `tiktok_host_account`, `tiktok_helper_account`, `chat_handle` ;
  * `custom_backgrounds`, `like_goal`, `poll`, `tapper_config`, `article` ;
  * `video_yt_autoplay`, `video_yt_loop`, `video_yt_controls`, `video_yt_mute`.
* Avant cela, `main` charge déjà l'état complet avec `load_initial_state()` : les autres champs, comme `saved_annonces` (annonces gardées, 2.7.0) ou `spectrum_boost_pct`, sont donc conservés d'un lancement à l'autre.

### Écriture et chargement sans perte (2.13.0)
* **Écriture atomique** (`write_file_atomic`) : chaque fichier est écrit dans `<nom>.tmp`, puis renommé par-dessus l'ancien. Une coupure pendant l'écriture laisse l'ancien fichier intact, jamais un fichier à moitié écrit. `write_state_files()` l'applique à `live_state.json` et `studio_preferences.json`.
* **Chargement de secours** (`load_initial_state`) : la régie essaie `live_state.json`, puis sa copie `studio_preferences.json`, puis `live_state.json.bak`. Un BOM UTF-8 éventuel est ignoré.
  * Quand `live_state.json` se lit, il est recopié dans `live_state.json.bak` : c'est le dernier état lisible, pour le démarrage suivant.
  * Quand il ne se lit pas, il est gardé tel quel dans `live_state_illisible_<horodatage>.json` au lieu d'être écrasé, et le problème est noté dans `run_diag.log`.
  * Avant 2.13.0, un `live_state.json` illisible donnait un état vide, qui écrasait les deux fichiers une seconde plus tard : toutes les annonces gardées et les réglages étaient perdus.

### Autres fichiers (lus/écrits dans le dossier du studio)
| Fichier | Contenu |
| :--- | :--- |
| `bot_config.json` | Filtre anti-insultes, déclencheurs du bot (`emergency`, `pin`, `jingle`) |
| `emergency_numbers.json` | Liste des numéros d'aide affichés |
| `jingles_library.json` | Bibliothèque de jingles |
| `video_library.json` | Dossier et liste des vidéos locales |
| `branches.json` | Branches du live (voir §3), créé au premier lancement |

**Dossiers et fichiers exclus de Git** (`.gitignore`) : `live_state.json`, `studio_preferences.json`, `live_state.json.bak` (`*.bak*`), `live_state_illisible_*.json`, `*.json.tmp`, `journaux/`, les `.exe`, `*.lnk`, `videos/`, `rust_studio/target/`.

### Annonces gardées (2.13.0)
* `SavedAnnonce` : `has_title`, `title`, `text`, et le défilement `scroll` (`""`, `"horizontal"`, `"vertical"`), `scroll_speed` (1 à 3), `scroll_only_overflow`. Les annonces gardées avant 2.13.0 se lisent avec « aucun défilement ».
* Champs de l'encart dans `FullLiveState` : `custom_box_scroll`, `custom_box_scroll_speed`, `custom_box_scroll_only_overflow` ; `custom_box_saved_idx` (annonce de la liste chargée dans le cadre, pour « Remplacer ») ; `custom_box_draft` (texte pas encore gardé, remplacé par une autre annonce, récupérable).
* Fonctions communes à l'interface et aux raccourcis : `current_annonce`, `load_saved_annonce` (garde le brouillon avec `stash_annonce_draft`), `toggle_saved_annonce` (affiche, ou retire si c'est déjà l'annonce à l'écran, comparée par `same_content`).
* Interface : `annonce_tiles()` (tuiles, dans le bloc Annonce et dans `section_annonces_rapides()` de 🔴 Direct) et `apply_annonce_action()` pour l'enum `AnnonceAction` (Toggle, Load, SaveNew, Replace, NewBlank, RestoreDraft, ForgetDraft, MoveUp, MoveDown, Duplicate, Delete, UndoDelete). Les index `custom_box_saved_idx` suivent les déplacements et suppressions. La dernière suppression est gardée 10 s dans `annonce_deleted` (pas sur disque).
* Défilement sur les scènes : `window.annonceScrollApply(textEl, st)` dans `stage_subtitles.js` (servi par `/subs.js`).
  * Bandeau : une ligne (retours à la ligne → « • ») en deux copies côte à côte, animées par la Web Animations API sur la largeur d'une copie, pour une boucle sans saut.
  * Générique : montée de la hauteur qui dépasse, avec 1,5 s de pause en haut et en bas. La zone visible est le reste de l'encart si sa hauteur est fixée (classe `cb-fixed`), sinon 4 lignes.
  * L'animation n'est reconstruite que si le texte, les réglages ou la taille de l'encart changent (clé comparée à chaque état reçu, toutes les 250 ms).
  * Pendant le défilement, la classe `cb-scrolling` désactive l'ajustement automatique (`fitWidget`) : la police garde la taille choisie.

> ⚠️ Des copies anciennes de ces fichiers existent encore dans `rust_studio/`. Elles ne sont plus utilisées : seules celles de la racine comptent.

---

## 🚀 15. Procédure de Déploiement & Maintenance

1. **Vérification rapide** :
   ```bash
   cd rust_studio
   cargo check
   ```
2. **Compilation** (les deux exe, avec l'icône intégrée par `build.rs`) :
   ```bash
   cd rust_studio
   cargo build --release --bins
   ```
3. **Déploiement** : copier `rust_studio/target/release/Telecommande_Live_Rust.exe` et `Musique_Live_TikTok.exe` à la racine du projet.
   * La régie doit être fermée, sinon l'exe est verrouillé.
   * Garder les précédents dans `rust_studio/target/exe_precedents/` permet de revenir en arrière.
4. **Lancement** : raccourci `Live Régie.lnk` (ou `Lancer_Studio_TikTok.bat`).
   * Le `.bat` travaille dans son propre dossier (`%~dp0`).
   * Il ferme une éventuelle instance orpheline et les `pythonw.exe`, puis démarre la régie.
   * Une seule instance de la régie peut tourner (mutex Windows).
5. **Scènes dans TikTok LIVE Studio (ou OBS)** :
   * Scène 9:16 : `http://127.0.0.1:8765/stage`
   * Scène 16:9 : `http://127.0.0.1:8765/stage_16_9`
   * Presse : `http://127.0.0.1:8765/article`
   * Urgences : `http://127.0.0.1:8765/urgences`
   * La fenêtre musique se capture par son titre, `MUSIQUE_LIVE_TIKTOK` (à ne pas renommer).
   * Les scènes s'ouvrent dans une fenêtre Edge `--app` intitulée `STUDIO_LIVE_TIKTOK 9:16` (608×1080) ou `STUDIO_LIVE_TIKTOK 16:9`. Le changement de format ferme la scène ouverte (`close_all_stage_windows`, `WM_CLOSE` sur les titres qui contiennent `STUDIO_LIVE_TIKTOK`) puis ouvre l'autre. Edge ignore `--window-size` quand il tourne déjà en arrière-plan : `place_stage_window_when_ready()` attend donc la fenêtre (jusqu'à 10 s), puis la place avec `SetWindowPos` selon la zone utile de l'écran (`SPI_GETWORKAREA`, pixels réels). La 16:9 occupe 80 % de la zone, en haut à gauche, jamais en plein écran ; la 9:16 occupe 95 % de la hauteur.
   * Les fenêtres capturables (scènes, presse, urgences) sont lancées par `spawn_capture_window()` dans un **Edge dédié** (`--user-data-dir=edge_scene_profile`). Sans profil séparé, un Edge déjà lancé en arrière-plan (démarrage rapide, `--no-startup-window`) ignore `--disable-renderer-backgrounding`, `--disable-features=CalculateNativeWinOcclusion`, etc. : la page cachée derrière TikTok se met en veille et ne se met plus à jour.
   * Une fenêtre réduite ne peut pas être capturée. `stage_windows()` (`EnumWindows` + `IsIconic`) est vérifiée chaque seconde : si une scène est réduite, la régie affiche un bandeau, et le bouton « Afficher la scène » appelle `restore_stage_windows()` (`SW_SHOWNOACTIVATE`).
6. **Chat TikTok** : le pont `tiktok_chat_bridge.py <pseudo>` nécessite `pip install TikTokLive` (7.x).
7. **Sous-titres YouTube** : `python -m pip install youtube-transcript-api` (testé avec la 1.2.5). Si YouTube change son fonctionnement, `python -m pip install -U youtube-transcript-api`.

**Méthode de test sans fermer la régie de production** : impossible, à cause du mutex d'instance unique et du port 8765. Il faut fermer la régie avant de lancer une version de test. Avant chaque test, sauvegarder `live_state.json` et `studio_preferences.json`.

---

## 🏷️ 16. Identité, Version & Publication

* **Nom** : Live Régie. Le titre de fenêtre `Live Régie — régie de live` est défini par la constante `APP_WINDOW_TITLE`, qui sert aussi à remettre la fenêtre au premier plan.
* **Logo** : console de régie à 3 curseurs (couleurs des branches) et point rouge « en direct ».
  * Il est généré en vectoriel par `tools/generer_logo.ps1` : PNG 256 et 512, et `.ico` 16 à 256 px (bitmaps 32 bits jusqu'à 128 px, PNG pour 256 px).
  * L'icône de fenêtre vient de `assets/logo/live_regie_256.png` (`include_bytes!`).
  * L'icône des exe et leurs métadonnées (nom, description, version) viennent de `build.rs` (`winresource`). Sans `rc.exe`, la compilation passe, mais sans icône, avec un avertissement.
  * Le raccourci `Live Régie.lnk` est créé par `tools/creer_raccourci.ps1` (`-Bureau` pour une copie sur le Bureau).
* **Versions** : `MAJEUR.MINEUR.CORRECTIF` dans `rust_studio/Cargo.toml`, affichée dans la régie. Le détail de chaque version est dans [CHANGELOG.md](../CHANGELOG.md).
* **Publication d'une version** :
  1. mettre à jour `Cargo.toml` et le `CHANGELOG.md` ;
  2. compiler et déployer (§15) ;
  3. committer, puis poser le tag `git tag -a vX.Y.Z -m "…"` ;
  4. pousser `main` et le tag (`git push origin main --tags`).
* **Git** : on développe sur une branche dédiée (`feat/…`, `fix/…`, `release/…`), puis on fusionne dans `main` en avance rapide. Dépôt privé : `github.com/bililbot/tiktok_briser_le_silence`.

---

## 🖼️ 17. Encarts Adaptatifs & Mise en Page des Scènes

* **Encarts déplaçables** (`.draggable-widget`) : position et taille en pourcentage de la scène (`stageRoot`).
* **Sauvegarde** (`saveLayout`) : `{leftPct, topPct, widthPct, heightPct}` par encart.
  * Elle est fusionnée avec la disposition précédente, pour que les encarts masqués gardent leur position.
  * Elle est écrite dans le `localStorage` (clé `bls_stage_layout_v4` en 9:16, `bls_stage_layout_16_9_v2` en 16:9) **et** envoyée à la régie par `POST /layout_save`.
* **Régie** : `FullLiveState.stage_layouts["9_16" | "16_9"]` est persisté avec l'état.
  * Au premier état reçu, la scène applique la disposition de la régie.
  * Si la régie n'en a pas encore, la scène lui transmet celle de son navigateur (migration).
  * `stage_layout_reset_id` est incrémenté par « ↺ Réinitialiser la mise en page ». Les scènes ouvertes appellent alors `resetWidgetPositions()`. Une scène rouverte plus tard compare cet identifiant à `localStorage[<clé>_reset]` et oublie sa disposition locale périmée.
* **Ajustement du contenu** (`fitWidget`), pour l'annonce, les urgences, l'avertissement et la question épinglée :
  * le contenu de la carte est enveloppé une fois dans `.fit-zoom`, qui reprend la disposition flex de la carte ;
  * quand l'encart a une hauteur explicite, une recherche dichotomique (12 itérations) trouve le plus grand `zoom` CSS, entre 0,2 et 4, pour lequel la carte ne déborde pas (`scrollHeight` / `scrollWidth` ≤ taille visible) ;
  * le résultat est mis en cache sur « taille du cadre + HTML du contenu » ;
  * le calcul est relancé par un `ResizeObserver` et à chaque état reçu (`applyAdaptive`) ;
  * au début d'un redimensionnement, la hauteur de ces encarts est figée, si bien qu'élargir le cadre agrandit le texte ;
  * la grille des urgences passe en `repeat(auto-fit, minmax(12em, 1fr))`.
* **Vidéo** : avec une hauteur explicite, `#videoWidget.fill-on` fait occuper à la zone vidéo toute la hauteur, sous le bandeau. `object-fit` suit `video_fit` (`contain` ou `cover`). L'iframe YouTube remplit l'encart et cadre elle-même la vidéo.
* **Réglages** (⚙️ Réglages → « Mise en page des scènes ») : `fit_content_auto`, `video_fit`, réinitialisation.
* **Encart des numéros d'urgence** (réglages communs à la régie : `emergency_layout_controls()`, appelée dans la fenêtre de configuration et dans le volet Sécurité) :
  * `emergency_scale_pct` (60 à 250 %) : taille des numéros et des descriptions, et du titre via la variable CSS `--emerg-scale` ;
  * `emergency_columns` : `0` = automatique (`auto-fit, minmax(12em, 1fr)` en 16:9, 2 colonnes en 9:16), sinon `repeat(n, minmax(0, 1fr))` posé en style inline sur `#emergGridList` ;
  * `emergency_wrap` (vrai par défaut) : classe `.emerg-wrap`, les descriptions passent à la ligne au lieu d'être coupées par « … » ;
  * `emergency_pos_16_9` + `emergency_preset_id` : l'emplacement Gauche / Droite / Bandeau n'est plus imposé par des classes CSS en `!important` (qui empêchaient d'étirer l'encart). Il est appliqué en style inline par `applyEmergPreset()` : au premier état si aucune mise en page n'est enregistrée pour l'encart, puis à chaque clic dans la régie (l'identifiant change), suivi de `saveLayout()`.
  * `applyEmergOptions()` remet à zéro le cache de `fitWidget` quand un de ces réglages change.