<p align="center"><img src="../assets/logo/live_regie_256.png" width="96" alt="Logo Live Régie"></p>

# 📘 Guide utilisateur — Live Régie

**Live Régie** est la régie de ton live **TikTok LIVE Studio** sur PC. Depuis une seule fenêtre, tu pilotes :
- ce qu'affichent tes scènes : thème du live, titres, fonds, vidéos, articles, sondages ;
- les outils de sécurité : numéros d'aide, bouclier anti-raid, avertissement de sujet sensible ;
- le lien avec ton public : chat, questions épinglées, remerciements, demandes d'aide ;
- le rythme de l'émission : chrono de débat, jingles, journal du live.

> Ce guide explique **comment s'en servir**. Le fonctionnement interne est décrit dans la [documentation technique](DOCUMENTATION_TECHNIQUE_STUDIO_TIKTOK.md).

---

## 1. Avant la première utilisation

**Il te faut :**
- Windows 10 ou 11 ;
- **TikTok LIVE Studio** ;
- **Python** et la bibliothèque **TikTokLive**, pour recevoir le chat dans la régie. Une seule fois, dans un terminal :
  ```
  pip install TikTokLive
  ```
- pour les **sous-titres des vidéos YouTube**, une seule fois aussi :
  ```
  python -m pip install youtube-transcript-api
  ```

**Lancer Live Régie** : double-clique sur le raccourci **Live Régie** (avec le logo) dans le dossier du projet.
- Pour l'avoir aussi sur le Bureau, lance une fois `tools\creer_raccourci.ps1 -Bureau` (clic droit → *Exécuter avec PowerShell*).
- Une seule régie peut être ouverte à la fois. Si tu la relances, l'ancienne est fermée proprement.

---

## 2. Brancher les scènes dans TikTok LIVE Studio

La régie affiche tes scènes à des adresses locales, visibles uniquement sur ton PC :

| Scène | Adresse |
| :--- | :--- |
| Scène verticale 9:16 (format TikTok) | `http://127.0.0.1:8765/stage` |
| Scène paysage 16:9 | `http://127.0.0.1:8765/stage_16_9` |
| Fenêtre revue de presse | `http://127.0.0.1:8765/article` |
| Fenêtre numéros d'urgence | `http://127.0.0.1:8765/urgences` |

**Dans TikTok LIVE Studio** :
- si ta version propose une source de type **lien / page web**, colle directement l'adresse de la scène ;
- sinon, ouvre l'adresse dans Chrome ou Edge, puis ajoute une source **Capture de fenêtre** sur cette fenêtre. Le bouton 🪟 de la régie ouvre les scènes pour toi.

**Les fenêtres de scène** s'ouvrent toutes seules au lancement, et quand tu changes de format. Dans la liste de TikTok LIVE Studio, elles s'appellent :
- `STUDIO_LIVE_TIKTOK 9:16` pour la scène verticale ;
- `STUDIO_LIVE_TIKTOK 16:9` pour la scène paysage.

Le plus simple est de créer une source **Capture de fenêtre** pour chacune. Quand tu changes de format, la source correspondante retrouve sa fenêtre toute seule.

> ⚠️ **Ne réduis jamais une fenêtre de scène** dans la barre des tâches. Une fenêtre réduite ne peut pas être capturée, et elle disparaît de la liste de TikTok. Laisse-la derrière TikTok LIVE Studio. Si elle est réduite, la régie affiche un bandeau orange avec un bouton **Afficher la scène**.

**La fenêtre musique** (`MUSIQUE_LIVE_TIKTOK`, pochette + titre en cours) s'ajoute aussi en **Capture de fenêtre**.

> 💡 La régie doit rester ouverte pendant le live : c'est elle qui fait vivre les scènes. Tu peux la réduire.

### Pas à pas : ajouter (ou réparer) la scène dans TikTok LIVE Studio

**1. Choisis l'orientation dans TikTok.** En haut du panneau des sources, TikTok LIVE Studio a son propre interrupteur **📱 portrait / ▭ paysage**. Chaque orientation a **ses propres sources** :
- en **📱 portrait**, ajoute la scène **9:16** ;
- en **▭ paysage**, ajoute la scène **16:9**.

Bascule ensuite la régie sur le même format (bouton 9:16 / 16:9 en haut de la régie), pour que la bonne fenêtre soit ouverte.

**2. Repère une source perdue.** Une source affichée **en rouge** (ici `msedge.exe`) signifie que TikTok **ne trouve plus la fenêtre** : elle a été fermée, réduite, ou son nom a changé (par exemple après une mise à jour de Live Régie). Clique dessus pour la réparer.

<p align="center"><img src="images/tiktok_1_source_perdue.png" width="320" alt="Source msedge.exe en rouge dans TikTok LIVE Studio"></p>

**3. Choisis le programme.** Dans la fenêtre qui s'ouvre, déroule **« Sélectionne un programme »**.

<p align="center"><img src="images/tiktok_2_choisir_programme.png" width="420" alt="Liste « Sélectionne un programme » vide"></p>

**4. Prends la fenêtre qui porte le bon format**, `msedge.exe STUDIO_LIVE_TIKTOK 16:9` (ou `… 9:16` en portrait). L'aperçu doit montrer ta scène. Laisse **« Capturer le curseur »** décoché, puis clique **Appliquer**.

<p align="center"><img src="images/tiktok_3_scene_16_9.png" width="420" alt="Fenêtre STUDIO_LIVE_TIKTOK 16:9 sélectionnée, aperçu de la scène paysage"></p>

> ⚠️ **Ne choisis pas une fenêtre nommée seulement `STUDIO_LIVE_TIKTOK`**, sans « 9:16 » ni « 16:9 ». C'est une ancienne fenêtre de scène, ouverte avant la mise à jour, qui se fermera au prochain changement de format. Ferme-la, ou relance Live Régie.
>
> <p align="center"><img src="images/tiktok_4_ancienne_fenetre.png" width="360" alt="Ancienne fenêtre STUDIO_LIVE_TIKTOK sans format"></p>

**5. Garde la fenêtre de scène ouverte**, comme TikTok le rappelle (« Garde la fenêtre du programme ouverte sur ton bureau ») : derrière TikTok LIVE Studio, **jamais réduite**. Si elle est réduite, la régie affiche un bandeau orange **Afficher la scène**.

---

## 3. Tour de la régie

### La barre du haut (toujours visible)
- **🛡️ BOUCLIER ANTI-RAID (F8)** : le bouton d'urgence en cas d'attaque dans le chat (voir §5).
- **LIVE RÉGIE v2.21.0** : le nom et la version.
- **Les voyants** à côté :
  - **● Chat** (vert) ou **○ Chat** (gris) indique si le chat est connecté ; le détail s'affiche au survol, et **un clic sur ○ Chat lance la connexion** ;
  - **🆘 N** (rouge) apparaît quand des demandes d'aide sont à traiter ; un clic ouvre le Bilan.
- **🚀 Lancer TikTok Studio** (rose) : ouvre TikTok LIVE Studio. Quand il est déjà ouvert, le bouton devient **🎬 TikTok Studio** (gris) et un clic ramène sa fenêtre devant.
- **Format** : bascule entre les scènes 9:16 et 16:9.
- **🖥️ Plein cadre TikTok** (scène 16:9) : met la scène en plein écran, sans barre de titre et à la taille exacte de l'écran, puis la place derrière tes fenêtres. Dans TikTok LIVE Studio, la capture de fenêtre « STUDIO_LIVE_TIKTOK 16:9 » remplit alors tout le cadre, sans recadrage. Le bouton devient **🖥️ Plein cadre ✓** ; un second clic remet la fenêtre normale. Si la scène est rouverte, reclique dessus.
- **Mode Mini** : une petite fenêtre avec l'essentiel, à garder dans un coin de l'écran.
- **Fermer la régie** (la croix de la fenêtre) ferme aussi toutes les fenêtres qu'elle a ouvertes : la scène, la revue de presse, les numéros d'urgence et la boîte à musique. Tes autres fenêtres de navigateur ne sont pas touchées.
- **Les boutons de branches** (💜 VSS & Inceste, ✊ Politique, 🎸 Musique, ☕ Chill…) changent le thème du live. Les 3 premiers ont les raccourcis **F9, F10, F11**.
- **Les boutons rapides** (violets ou colorés quand c'est affiché) :
  - **[!] Urg.**, **[TW]**, **[VID]** : afficher / masquer les numéros d'urgence, l'avertissement de sujet sensible et la vidéo ;
  - **Lecteur** : afficher / masquer le lecteur musique des scènes (pochette, titre, artiste, barres de son). Le titre change moins d'une demi-seconde après le morceau, et les barres suivent le son qui sort du PC : basses à gauche, aigus à droite. Pour qu'elles montent plus ou moins haut, règle **📊 Barres de son, boost** dans l'encart « Musique détectée sur le PC » (180 % par défaut) ;
  - **Barre** : afficher / masquer la petite barre d'infos tout en bas des scènes ;
  - **🎵 Jukebox** : ouvre la fenêtre musique séparée.

### Les onglets
| Onglet | À quoi il sert |
| :--- | :--- |
| **🟢 En cours** | Tout ce qui est utilisé en ce moment, réuni au même endroit et mis à jour tout seul : annonce, vidéo, numéros d'urgence, avertissement, chrono, revue de presse, question épinglée, sondage, jauge de likes, jukebox, lecteur musique, bouclier. Un outil apparaît dès que tu l'utilises et disparaît quand tu l'arrêtes. Le nombre d'outils actifs s'affiche sur l'onglet, par exemple « 🟢 En cours (3) » |
| **🔴 Direct** | Pendant le live : chrono de débat, branche active, textes de la scène, sons et jingles |
| **🖼️ Contenus** | Ce que tu montres : vidéo (YouTube ou fichiers), annonce, revue de presse, musique en cours |
| **👥 Public** | Ton public : chat et questions épinglées, jukebox, sondages, jauge de likes |
| **📝 Bilan** | Demandes d'aide à recontacter, journal du live |
| **📡 Stream** | La diffusion sur **YouTube** en même temps que TikTok (voir §5, « Diffuser aussi sur YouTube »), et sa configuration : où se trouve TikTok LIVE Studio (et s'il doit s'ouvrir avec la régie), tes plateformes avec leur serveur et leur clé, l'image et le son à envoyer, et le moteur FFmpeg. Kick, Facebook et Twitch peuvent déjà être préparées ; elles seront diffusées dans une prochaine version |
| **⚙️ Réglages** | Tout ce qui se configure une fois : branches, mise en page des scènes, sécurité (numéros d'urgence, avertissement), remerciements, comptes TikTok, auto-tappeur |

> 💡 Dans **🟢 En cours**, l'annonce, la vidéo, le chrono, les numéros d'urgence et l'avertissement s'affichent en entier, utilisables directement. Les autres outils ont une carte avec un bouton pour les arrêter et un bouton **↗ Ouvrir l'outil** qui t'emmène à l'outil complet.
>
> 💡 La règle : les onglets de **🔴 Direct** à **📝 Bilan** servent **pendant** le live ; tout ce qui se règle à l'avance est dans **⚙️ Réglages**, rangé en volets que tu ouvres d'un clic.

---

## 4. Préparer un live (check-list)

1. Lance **Live Régie**, puis **TikTok LIVE Studio**, et vérifie que les scènes s'affichent.
2. Le chat **se connecte tout seul** au lancement de la régie dès que ton pseudo est renseigné (onglet **👥 Public**, champ « Pseudo TikTok »). Sinon, clique **⚡ Connecter au Live** ou le voyant **○ Chat** en haut.
   - Tu peux le faire **avant** de démarrer le live : la régie se connectera toute seule dès que tu seras en direct.
3. Choisis la **branche** du jour dans la rangée du haut.
4. Si le sujet est sensible, active **[TW]** (avertissement) et vérifie les **numéros d'urgence** (**[!] Urg.**).
5. Clique sur **👁 Aperçu** (bloc Remerciements) pour vérifier que la bulle s'affiche bien sur ta scène.

---

## 5. Pendant le live

### Changer de thème (branche)
Clique sur une branche en haut, ou appuie sur **F9 / F10 / F11**. Le fond, les couleurs, le titre et les textes changent d'un coup.
- Sur une branche comme VSS, les numéros d'urgence s'affichent automatiquement : c'est réglable par branche.
- **Branche active** (onglet Direct) :
  - **↺ Remettre les textes par défaut** annule tes modifications de textes ;
  - **💾 Garder les textes actuels comme défaut** fait de tes textes actuels les textes de la branche.

### Donner la parole : le chrono de débat
Onglet **🔴 Direct** → **⏱️ CHRONO DE DÉBAT** :
- écris le nom de la personne (facultatif), puis clique **▶ 1 min**, **▶ 3 min** ou **▶ 5 min** ;
- en cours de route : **+30 s**, **⏸ Pause** / **▶ Reprendre**, **⏹ Stop** ;
- sur la scène, la pastille passe à l'**orange** à 30 s, puis au **rouge** à 15 s. Un **gong** discret sonne à la fin.

### En cas de raid ou de dérapage : le bouclier
Appuie sur **F8** (ou sur le gros bouton rouge) :
- la scène est entièrement **masquée** par un écran « Pause modération », avec les numéros d'aide ;
- le chat ne peut plus déclencher de sons ni épingler de messages ;
- tu peux changer le message du bouclier dans la régie ;
- appuie de nouveau sur **F8** pour reprendre.

> Les demandes d'aide du chat restent prises en compte même pendant le bouclier.

### Mettre une question en avant
- **F2** épingle la **dernière question** posée dans le chat (un message avec un « ? »). Rappuie pour la retirer.
- Tu peux aussi épingler n'importe quel message depuis l'onglet **👥 Public** (bouton **📌**).
- Les spectateurs peuvent proposer une question en écrivant `!question`.

### Remercier ton public
Les remerciements sont **automatiques** : une bulle « 💜 Merci @pseudo pour 5 × Rose ! » apparaît pour les cadeaux, les partages et les follows.
- Une série de cadeaux ne donne qu'une seule bulle, avec le total.
- Tu peux tout couper avec la case **Remerciements auto** (⚙️ Réglages → Remerciements automatiques).

### Les demandes d'aide 🆘
Quand quelqu'un écrit un mot comme « aide », « 119 », « 3919 » ou « urgence » :
- les numéros d'aide s'affichent ;
- le message est noté dans **🆘 DEMANDES D'AIDE** (onglet 📝 Bilan). Un voyant rouge **🆘 N** apparaît aussi dans la barre du haut : un clic ouvre le Bilan. Cette liste est **privée** : elle n'apparaît jamais sur le live.
- **📋** copie le pseudo, pour retrouver la personne sur TikTok après le live. **✅ Traité** la marque comme traitée.

### Sons, vidéos, articles, sondages
- **Sons** : onglet **🔴 Direct**, bloc **Sons & jingles**. **F1** lance la sirène.
- **Vidéo** : onglet **🖼️ Contenus**. Colle un lien YouTube ou choisis une vidéo de ton PC. **F12** l'affiche ou la masque.

### Tes chaînes YouTube
Dans **🖼️ Contenus**, sous le bloc Vidéo, le bloc **📺 Mes chaînes YouTube** évite de copier-coller les liens.
1. Tape le **@pseudo** de la chaîne (ou colle son adresse), puis clique **➕ Ajouter la chaîne**.
2. Clique sur le nom d'une chaîne pour voir ses vidéos.
3. **▶ Sur le live** lance la vidéo sur la scène. **📋 Charger** la prépare sans l'afficher : tu la montreras ensuite avec F12.
4. **🔍** cherche un titre dans toutes tes chaînes. **☆** met une vidéo dans tes **⭐ Favoris**.

Les listes se mettent à jour à l'ouverture de la régie ou avec **🔄 Actualiser**. YouTube ne donne que les 15 dernières vidéos d'une chaîne, mais la régie garde aussi celles qu'elle a déjà vues, jusqu'à 60 par chaîne. Pour une vidéo plus ancienne, colle son lien ; mets en favori celles que tu veux retrouver.

### Tes playlists YouTube

**Vérifier si une chaîne a des playlists** : clique sur la chaîne, puis sur **📃 Playlists de la chaîne**. La régie affiche « ✅ 3 playlists publiques sur cette chaîne » avec leur liste, ou « ❌ Cette chaîne n'a aucune playlist publique ». **🔄** vérifie à nouveau.

Pour chaque playlist de la liste :
- **➕ Enregistrer** l'ajoute à tes playlists : elle apparaît en puce **📃 Nom (nombre de vidéos)** à côté de tes chaînes ;
- **👁 Voir** montre ses vidéos sans l'enregistrer (puce **👁 … (aperçu)**). Tu peux l'enregistrer ensuite avec **➕ Enregistrer cette playlist**, ou fermer l'aperçu ;
- une playlist déjà enregistrée affiche **✅ Enregistrée**, avec **🗑️ Supprimer** pour la retirer (la régie demande confirmation).

**Ajouter une playlist d'une autre chaîne** : colle son lien (`youtube.com/playlist?list=…`, ou le lien d'une vidéo ouverte dans la playlist) dans le champ du haut ; le bouton devient **➕ Ajouter la playlist**.

**Lire une playlist sur le live** : clique sur sa puce, puis :
- **▶ Lire toute la playlist** commence à la 1re vidéo ;
- **▶ Sur le live** à côté d'une vidéo commence à cette vidéo.

À la fin de chaque vidéo, la suivante part toute seule, même si la régie est réduite. Une barre **📃 PLAYLIST « … » — vidéo 3/12** apparaît dans le bloc des chaînes et dans 🟢 En cours :
- **⏮ Précédente / ⏭ Suivante** ;
- **🔁 Boucle** : recommence au début à la fin. Sans boucle, la vidéo quitte le live après la dernière ;
- **🔀 Aléatoire** : les vidéos suivantes partent dans le désordre ;
- **⏹ Arrêter la playlist** : la vidéo en cours continue, mais plus rien ne s'enchaîne. Choisir une autre vidéo à la main arrête aussi la playlist.

La pause, la vidéo centrée et « vidéo seule » marchent comme d'habitude. Une vidéo que son auteur interdit d'intégrer est sautée automatiquement. Pendant une playlist, les vidéos ne bouclent pas et démarrent toutes seules, même si ces options YouTube sont réglées autrement.

**Limites** : environ 100 vidéos lues par playlist, et environ 30 playlists affichées par chaîne. Les playlists **privées** (dont « À regarder plus tard » et « J'aime ») et les **Mix** automatiques ne peuvent pas être lus. Passe une playlist privée en **Non répertoriée** sur YouTube : elle reste invisible pour le public, mais la régie peut la lire avec son lien.

### Pendant la vidéo : disposition spéciale, puis retour à la normale
Dans le bloc Vidéo, le volet **🎞️ Pendant la vidéo** règle ce qui se passe le temps d'une vidéo :
- **Disposition spéciale** (cochée par défaut) : la vidéo passe en grand au centre. Pour une autre disposition, **déplace et redimensionne les encarts directement sur la scène pendant une vidéo** : la régie s'en souvient pour les vidéos suivantes. **↺ Disposition vidéo par défaut** efface cette disposition.
- **🎬 Vidéo seule à l'écran** (cochée par défaut) : pendant la lecture, **rien d'autre n'apparaît sur la scène** : ni les encarts déjà affichés, ni les remerciements, le chrono ou les jingles vidéo qui surgiraient. Seul le **bouclier anti-raid** reste toujours visible. Décoche-la pour choisir toi-même les encarts à cacher (annonce, question épinglée, presse…).
- **⏸ Pause / ▶ Reprendre** : le gros bouton sous « Afficher la vidéo » met la vidéo du live en pause, puis la relance. Il marche pour YouTube comme pour les fichiers, et se trouve aussi dans 🟢 En cours et dans 📺 Mes chaînes YouTube.
- **Retirer la vidéo du live quand elle se termine** (coché par défaut, sauf si « Boucle » est cochée).

Quand la vidéo s'arrête (F12, bouton ou fin de la vidéo), **chaque encart reprend exactement sa place d'avant** et les encarts masqués réapparaissent.

### Sous-titres des vidéos
Onglet **🖼️ Contenus**, sous le bouton d'affichage de la vidéo, choisis l'**affichage** :
- **🎬 Vidéo seule** : comme avant ;
- **🎬 Vidéo + sous-titres** : la vidéo, et un encart de sous-titres en gros caractères ;
- **🔊 Son + sous-titres** : l'image de la vidéo disparaît du live, le son continue, et l'encart affiche les sous-titres avec « 🔊 En écoute ». Pratique pour un témoignage dont tu ne veux pas montrer l'image.

D'où viennent les sous-titres :
- **Vidéo YouTube** : récupérés automatiquement. **Langue** : « fr » par défaut ; tu peux en mettre plusieurs par ordre de préférence (« fr,en »). Sans sous-titres dans ta langue, ceux de la langue parlée dans la vidéo sont utilisés.
- **Vidéo de ton PC** : pose un fichier de sous-titres **du même nom** à côté de la vidéo (`temoignage.mp4` + `temoignage.srt`, ou `.vtt`).

Le **témoin** sous ces réglages dit, dès que tu choisis la vidéo, si des sous-titres ont été trouvés (✅), s'il n'y en a pas (⚪) ou si YouTube a refusé la demande (❌).

**⚠️ Sous-titres dans une autre langue** : beaucoup de vidéos n'ont que des sous-titres anglais. Le français vient alors d'une **traduction automatique** (par YouTube, sinon par Google Traduction, sans rien installer de plus). Ces services la refusent parfois pendant un moment : le témoin passe en orange, les sous-titres s'affichent dans la langue d'origine, et la régie **réessaie toute seule toutes les 5 minutes**. Une fois la traduction obtenue, elle est **gardée en mémoire** pour les prochains lives. Le bouton **🔄 Recharger** relance la recherche tout de suite (utile aussi après avoir posé un fichier `.srt`).

Pour être sûr d'avoir du français pendant le live, lance la vidéo dans la régie **quelques heures avant** : si la traduction est refusée sur le moment, elle a le temps d'arriver et d'être gardée.

L'encart des sous-titres se **déplace et s'étire** comme les autres : le texte grandit avec sa largeur. Réglage **Taille** en plus. Les boutons lecture, pause et ±10 s de la régie marchent maintenant aussi pour les vidéos YouTube.
- **Article** : onglet **🖼️ Contenus**, volet **Revue de presse**. Colle le lien, clique **🪄 Extraire**, puis ouvre la fenêtre dédiée.
- **Sondage** : onglet **👥 Public**. Écris la question et les choix ; les spectateurs votent en tapant `!1`, `!2`, `!3` ou `!4`.
- **Encart d'annonce** : onglet **🖼️ Contenus**, bloc **Annonce** (voir ci-dessous).

### Les annonces

L'encart d'annonce affiche un message sur la scène : un titre facultatif et un texte. **F4** l'affiche ou le masque.

**Préparer plusieurs annonces** (onglet 🖼️ Contenus, bloc Annonce) :
1. Clique **➕ Nouvelle annonce** : le cadre se vide et l'encart est masqué sur le live pendant que tu écris. Tes annonces gardées ne bougent pas.
2. Écris le titre (case « 🏷️ Activer un Titre ») et le texte, et choisis le défilement si tu en veux un.
3. Clique **💾 Enregistrer comme nouvelle annonce** : elle s'ajoute à la liste **📚 MES ANNONCES EN MÉMOIRE**.
4. Recommence à l'étape 1 pour la suivante.

Un **bandeau** au-dessus du cadre dit toujours ce que tu as sous les yeux :
- **📌 Annonce n°2 de ta liste** : le cadre contient une annonce gardée, sans modification ;
- **✏️ Tu modifies l'annonce n°2** : tu as changé une annonce de la liste. **✏️ Remplacer l'annonce n°2** enregistre tes modifications à sa place (pas de doublon) ; **💾 Enregistrer comme nouvelle annonce** en fait une annonce de plus ;
- **🆕 Nouvelle annonce, pas encore gardée** : le texte n'est pas encore dans ta liste.

**La liste** : chaque annonce a un numéro, et les 5 premières un raccourci (⇧F1 à ⇧F5).
- **📢 Afficher** la met sur le live ; si elle y est déjà (marquée 🔴), le bouton devient **⏹ Retirer**.
- **📝 Charger** la met dans le cadre pour la modifier, sans changer l'affichage.
- **⬆ ⬇** changent l'ordre (et donc les raccourcis), **📄** la duplique pour en faire une variante.
- **🗑️** la retire de la liste. Pendant 10 secondes, **↩️ Annuler la suppression** la remet à sa place.
- Si tu charges une annonce alors que le cadre contenait un texte pas encore gardé, ce texte n'est pas perdu : **↩️ Récupérer le brouillon** le remet dans le cadre.

**Choisir vite une annonce pendant le live** :
- les **tuiles** en haut du bloc Annonce, et le bloc **📢 ANNONCES RAPIDES** de l'onglet **🔴 Direct** : un clic affiche l'annonce (elle remplace celle qui est à l'écran), un 2e clic sur la même la retire. L'annonce à l'écran est en vert avec 🔴 ;
- au clavier, **Maj+F1** à **Maj+F5** font la même chose pour les annonces 1 à 5 de la liste.

**📜 Défilement du texte** (gardé avec chaque annonce) :
- **Aucun** : texte fixe ; la police s'ajuste pour tenir dans l'encart ;
- **↔ Bandeau** : le texte passe sur une ligne, de droite à gauche, en boucle, comme un bandeau d'info. Les retours à la ligne deviennent des « • » ;
- **↕ Générique** : le texte monte doucement, pour les textes longs. Il s'arrête un instant en haut et en bas, puis recommence ;
- **Vitesse** : 🐢 lent, moyen ou 🐇 rapide ;
- **Seulement si le texte ne tient pas** (coché par défaut) : un texte court reste fixe, seul un texte trop long défile.

Quand le texte défile, il garde la taille de police que tu as choisie. En mode générique, la zone visible est le reste de l'encart si tu lui as donné une hauteur sur la scène, sinon 4 lignes.

### Les annonces automatiques 🔁
Onglet **🔴 Direct** → **🔁 Annonces automatiques** :
1. Coche les annonces qui doivent tourner (elles suivent l'ordre de ta liste).
2. Règle le **temps entre deux annonces** (de la disparition de l'une à l'arrivée de la suivante) et le temps pendant lequel **chacune reste affichée**.
3. Clique **▶ DÉMARRER** : la première passe tout de suite. **⏭ La suivante maintenant** n'attend pas le minuteur.

Elles se mettent en pause toutes seules pendant une vidéo seule à l'écran, le bouclier, ou quand tu affiches ou écris une annonce.

### Le conducteur du live 🎬
Onglet **🔴 Direct** → **🎬 Conducteur du live** → **➕ Nouveau**, puis **✏️ Préparer les étapes**. Chaque étape peut changer la branche, afficher une annonce, lancer une vidéo, un chrono, un jingle et les numéros d'urgence. Pendant le live, **⏭ ÉTAPE SUIVANTE** ou **F7** lance tout d'un coup.

**Vidéo sensible** : coche **⚠️ Afficher l'avertissement** (il passe avant la vidéo, le temps choisi) et **📞 Numéros d'urgence quand la vidéo se termine**.

L'aide-mémoire de chaque étape n'est visible que dans la régie.

### La webcam sur la scène 📷
Onglet **🖼️ Contenus** → **📷 Webcam sur la scène** → **▶ ALLUMER**. La première fois, la fenêtre de la scène demande l'autorisation : clique **Autoriser**. Règle la position, la taille et la forme dans la régie, ou directement à la souris sur la scène.

Une caméra ne sert souvent qu'à un seul programme à la fois : ferme TikTok LIVE Studio, ou retire-lui la caméra. Par sécurité, la webcam est toujours éteinte au démarrage de la régie.

### Les paroles Spotify sur le live

Le volet **🎤 PAROLES SPOTIFY** (onglet 🖼️ Contenus, tout en bas) met les **paroles de Spotify** dans un encart de tes scènes 16:9 et 9:16. La ligne chantée suit la musique, puisque c'est Spotify qui l'affiche.

1. Dans Spotify, lance le morceau et montre ses paroles : le bloc **Paroles** du panneau de droite (« En cours de lecture »), ou la vue **Paroles** (bouton 🎤 en bas à droite).
2. Dans la régie, clique **👁️ AFFICHER SUR LE LIVE**, ou appuie sur **F6**.
3. Avec **🎯 Cadrer tout seul sur les paroles** (coché d'office), la régie trouve les paroles dans la fenêtre de Spotify et n'envoie qu'elles, sans les menus ni la pochette. Si les paroles bougent (tu fais défiler le panneau, tu agrandis la fenêtre), le cadre suit en une ou deux secondes. L'**aperçu** dans la régie montre ce qui part sur le live.
   Décoche la case pour régler le **✂️ Recadrage** à la main (gauche, haut, droite, bas, en %).
4. Place et redimensionne l'encart directement sur la scène, comme les autres. Tu peux aussi régler son **opacité** et l'arrondi de ses **coins**.

Bon à savoir :
- La fenêtre Spotify doit rester **ouverte**. Elle peut être cachée derrière d'autres fenêtres. Si tu la réduis, la régie la réaffiche (sans lui donner le focus), car Windows ne peut pas capturer une fenêtre réduite.
- **Le plus simple : agrandis les paroles dans Spotify** (la vue des paroles qui occupe toute la fenêtre). La régie prend alors toute la fenêtre, moins sa bordure. Si tu fais défiler les paroles à la main, Spotify arrête de suivre la chanson et affiche **Synchroniser** : clique dessus pour qu'elles suivent à nouveau.
- Dans le panneau de droite, le bloc Paroles dépasse souvent en bas : fais défiler le panneau pour le voir en entier, le cadre s'agrandit avec.
- L'encart se **cache tout seul** sur le live quand il n'y a pas de paroles à montrer : morceau sans paroles (Spotify le dit), ou paroles plus visibles dans Spotify depuis quelques secondes. Il revient dès que les paroles réapparaissent.
- C'est exactement ce que Spotify affiche qui passe sur le live, avec sa couleur de fond qui change à chaque morceau. Quand Spotify n'a pas de paroles, c'est son message « pas de paroles » qui s'affiche : masque l'encart.
- La capture ne tourne que pendant que l'encart est affiché. Elle utilise FFmpeg, le même que pour le stream YouTube (onglet 📡 Stream).
- L'encart se cache pendant une vidéo en mode « vidéo seule », et apparaît dans 🟢 En cours quand il est affiché.
- ⚠️ Les paroles des autres artistes sont protégées par le droit d'auteur : les montrer sur un live public, c'est les diffuser. Pour tes propres textes, aucun problème.

### Placer et redimensionner les encarts
Directement sur la scène, ouverte dans le navigateur ou dans TikTok LIVE Studio :
- **glisse** un encart pour le déplacer ;
- tire ses **bords ou son coin** pour le redimensionner.

Le contenu suit automatiquement :
- l'annonce, les numéros d'urgence, l'avertissement et la question épinglée **grossissent ou rétrécissent** pour remplir le cadre, sans jamais déborder ;
- la grille des numéros passe sur 1, 2 ou 3 colonnes selon la largeur ;
- la vidéo occupe tout son encart.

La disposition est **enregistrée par Live Régie** : tu retrouves la même dans TikTok LIVE Studio et dans le navigateur, même après une relance.

Réglages dans **⚙️ Réglages → 🖼️ Mise en page des scènes** :
- ajustement automatique activé ou non ;
- vidéo en « Cadre entier » ou en « Remplir » ;
- **↺ Réinitialiser la mise en page**, qui remet tous les encarts à leur place d'origine sur toutes les scènes.

### Diffuser aussi sur YouTube, Kick, Facebook…
La régie peut envoyer ce que montre TikTok LIVE Studio sur **une ou plusieurs plateformes en même temps** (YouTube, Kick, Facebook, Twitch…), sans OBS. La même image part partout.

**Une seule fois, pour préparer :**
1. Sur YouTube, active le direct (studio.youtube.com → Créer → Passer au direct). La toute première fois, YouTube demande d'attendre **24 heures**.
2. Dans **📡 Stream → Plateformes**, clique **➕ 🟥 YouTube**, puis colle ta **clé de flux** (studio.youtube.com → Passer au direct → Diffusion). L'adresse du serveur est déjà remplie.
   - **Kick** : clique **➕ 🟩 Kick**, puis colle le **serveur** (« Stream URL ») et la **clé** (« Stream Key ») : kick.com → Tableau de bord créateur → Paramètres → Stream. Le serveur est propre à ton compte.
   - **Facebook** : clique **➕ 🟦 Facebook**, puis colle la **clé de stream** : facebook.com/live/producer → Passer en direct → Logiciel de streaming. Choisis une **clé permanente** pour ne pas la recoller à chaque direct. Le serveur est déjà rempli. Un direct Facebook ne peut pas dépasser 8 heures.
   - Chaque carte affiche les **réglages conseillés** par sa plateforme. La régie les applique d'elle-même : image H.264, une image clé toutes les 2 s, son AAC 48 kHz. Quand plusieurs plateformes sont cochées, le débit reste sous la limite de la plus exigeante (Kick : 8 000 kbit/s ; Facebook : son 256 kbit/s), et la régie l'indique.
   - Chaque carte retient le serveur et la clé de chaque plateforme : si tu passes une carte de YouTube à Kick puis reviens à YouTube, ta clé YouTube revient. Seule la plateforme choisie sur la carte est diffusée. Pour diffuser sur plusieurs plateformes, fais **une carte par plateforme**.
3. Clique **📸 Aperçu de la capture** pour voir ce qui sera envoyé. Avec **🎯 Automatique** (bloc « Image et son », coché d'office), la régie trouve l'image du live dans TikTok LIVE Studio et enlève tout le reste : menus, chat, boutons. Elle la recherche à chaque aperçu et à chaque lancement de la diffusion, donc ça marche même si tu as agrandi ou déplacé la fenêtre.
   - Clique aussi **🖥️ Plein cadre TikTok** (à côté du bouton de la scène 16:9) : sinon la barre de titre de la scène apparaît en haut de l'image.
   - Ça marche aussi en mode **Invités multiples** : l'image envoyée comprend alors toi et les cases des invités. Si tu changes de mode pendant la diffusion, arrête puis relance la diffusion pour que la régie recadre de nouveau.
   - Si l'image n'est pas trouvée (message orange), la régie utilise le **recadrage à la main** (gauche, haut, droite, bas, en pixels).

**À chaque live :**
1. Ouvre TikTok LIVE Studio et lance ton live TikTok comme d'habitude.
2. Dans **📡 Stream → Diffusion**, ligne **Diffuser sur :**, coche la ou les plateformes de ce direct : une seule, ou plusieurs en même temps. Une plateforme dont le serveur ou la clé manque est grisée (« à compléter »).. Clique **▶ DIFFUSER SUR …** (le bouton nomme les plateformes cochées). Après quelques secondes, l'état passe à **🔴 EN DIRECT**, et un voyant rouge s'affiche dans la barre du haut. Si une plateforme refuse (clé périmée…), les autres continuent : regarde « Messages de FFmpeg ».
4. À la fin, clique **⏹ ARRÊTER LA DIFFUSION**. Fermer la régie arrête aussi la diffusion. Sur YouTube et Facebook, termine aussi le direct de leur côté si besoin.

> ⚠️ **Ne réduis pas TikTok LIVE Studio** dans la barre des tâches pendant la diffusion : une fenêtre réduite ne donne plus d'image, et la régie la réaffiche automatiquement. Tu peux en revanche la cacher derrière d'autres fenêtres.
>
> 🎤 Le son envoyé aux plateformes vient de ton **micro** et des **programmes** cochés dans « 🎚️ Sources du son » (voir ci-dessous), pas des réglages audio de TikTok LIVE Studio.
>
> 📶 Chaque plateforme ajoute environ 6 Mbit/s d'envoi sur ta connexion, en plus de TikTok.

### Faire un live TikTok sans TikTok LIVE Studio
Possible **seulement si TikTok donne une clé de stream à ton compte**. Pour le savoir, dans l'application TikTok : **➕ → LIVE**, puis cherche **PC et console** (ou **PC/Mac**). Si cette option n'existe pas, ton compte n'y a pas droit et TikTok LIVE Studio reste nécessaire.

1. **📡 Stream → Plateformes → ➕ TikTok** : colle l'URL du serveur et la clé. La clé peut changer à chaque live.
2. Clique **📱 Régler l'image pour TikTok** : la régie ouvre la scène 9:16 et l'envoie en vertical.
3. Allume la webcam (**🖼️ Contenus**) et choisis tes **Sources du son**.
4. Coche TikTok dans **Diffusion**, puis **▶ DIFFUSER**.

**Ce que tu perds sans TikTok LIVE Studio** : les invités et les effets TikTok. Le chat, les likes et les cadeaux continuent d'arriver dans la régie.

La même image part partout : si tu coches aussi YouTube, il reçoit l'image verticale.

### Choisir le son envoyé (🎚️ Sources du son)
Dans **📡 Stream → 🎚️ Sources du son**, chaque programme qui fait du son apparaît tout seul : Spotify, Chrome, TikTok LIVE Studio (la voix des invités), **Régie** (tes scènes, vidéos et jingles)… Le petit indicateur vert bouge quand il joue.
- **Case** : le son de ce programme part dans le Stream, ou pas. Décoche par exemple Discord ou les notifications.
- **Curseur** : son volume dans le Stream, de 0 à 200 %. Le micro a aussi le sien.
- **🎵 Musique** : clique pour marquer un programme comme musique. Spotify et les navigateurs le sont d'office.
- Sur chaque carte de plateforme, coche **🎵🚫 Sans musique** : cette plateforme reçoit le son sans les programmes marqués 🎵. Par exemple YouTube sans musique, pour éviter les blocages pour droits d'auteur, et Twitch avec.
- Les cases et les volumes marchent **aussi pendant la diffusion**. Le choix « Sans musique » d'une plateforme, lui, se règle avant de lancer.
- 🎧 Avec des haut-parleurs, ton micro capte la musique de la pièce : prends un casque pour un son « sans musique » vraiment propre.
- Le volume d'un programme dans le mélangeur de volume de Windows compte aussi : s'il y est très bas, il sera faible dans le Stream.

**🎙️ Baisser la musique quand je parle** : dans le Stream, les programmes marqués 🎵 descendent dès que tu parles, puis remontent. Si la musique baisse sans que tu parles, monte le niveau de déclenchement ; si elle ne réagit pas, baisse-le. Utilise un casque.

### Voir aussi le chat de Twitch et YouTube
Dans **📡 Stream → 💬 Chats des plateformes**, coche une plateforme et indique ta chaîne : ses messages arrivent dans le chat de la régie avec une pastille (🟪 Twitch, 🟥 YouTube). Ils passent par les mêmes outils que TikTok : demandes d'aide (avec la plateforme notée à côté du pseudo), filtre anti-insultes, questions, épinglage, jukebox. C'est de la lecture seule : pour répondre, va sur la plateforme.
- **Twitch** : tape juste le nom de ta chaîne. Aucun compte ni clé.
- **YouTube** : il faut une **clé d'API YouTube** gratuite (la régie explique comment l'obtenir en 5 min, dans « Comment obtenir la clé »). Indique ton **@pseudo**, ou mieux l'**adresse du direct** : chercher le direct de ta chaîne coûte beaucoup de quota. Le chat YouTube est lu toutes les 10 s, donc les messages arrivent avec un peu de retard. Le quota gratuit permet environ 4 h de chat par jour.
- **Kick** n'est pas encore possible : Kick n'offre pas d'accès officiel à son chat utilisable depuis ton PC.
- Le petit texte à droite de chaque plateforme dit si son chat est connecté (🟢), en attente (⏳/🔄) ou en erreur (❌, avec la raison).

### Si le chat se coupe
Pas besoin de toucher à quoi que ce soit : la régie **se reconnecte toute seule**. Le statut du chat indique « nouvelle tentative dans N s ».

---

## 6. Après le live

Onglet **📝 Bilan** → **📝 JOURNAL DU LIVE** → **🏁 Terminer le live & enregistrer le journal**.

Un fichier est créé dans le dossier `journaux/` (bouton **📂 Dossier**). Il contient :
- la durée et les chiffres : commentaires, cadeaux, partages, follows, demandes d'aide ;
- la chronologie : thèmes, chronos, bouclier, questions épinglées, sondages ;
- la liste des **demandes d'aide** de ce live, pour recontacter les personnes.

> 🔒 Ce fichier contient des messages de personnes vulnérables : il reste sur ton PC et n'est **pas** envoyé sur GitHub.

---

## 7. Raccourcis clavier

Ils fonctionnent même si la régie est réduite ou si tu es dans une autre fenêtre.

| Touche | Action |
| :--- | :--- |
| **F1** | Sirène (jingle alerte) |
| **F2** | Épingler / retirer la dernière question |
| **F3** | Afficher / masquer les numéros d'urgence |
| **F4** | Afficher / masquer l'encart d'annonce |
| **F6** | Afficher / masquer les paroles Spotify |
| **F7** | Étape suivante du conducteur |
| **Ctrl + Maj + 1 à 9** | Les 9 premiers jingles |
| **Maj+F1 … Maj+F5** | Afficher / retirer l'annonce 1 à 5 de ta liste |
| **F8** | Bouclier anti-raid |
| **F9 / F10 / F11** | 1re / 2e / 3e branche |
| **F12** | Afficher / masquer la vidéo |

> ⚠️ Comme ils sont globaux, appuyer sur F1 dans une autre application déclenche aussi la sirène. Avec **Maj** enfoncée, F1 à F4 ne font que choisir une annonce (pas de sirène, d'épingle ni d'urgences).

---

## 8. Personnaliser

### Les branches (thèmes du live)
Onglet **⚙️ Réglages** → volet **🎛️ Branches du live**. Ouvre une branche pour régler :
- le **nom du bouton** (avec emoji) et les **couleurs** ;
- l'étiquette et le titre affichés sur la scène, le sujet et le sous-titre par défaut ;
- le mode du bandeau, et l'affichage automatique des numéros d'urgence ;
- les **fonds d'écran** 9:16 et 16:9 (**📂 Choisir…**).

Tu peux aussi **➕ Ajouter** une branche, **⬆ Monter** pour changer l'ordre (et donc les raccourcis F9 à F11) ou **🗑 Supprimer**.

Rien n'est appliqué avant **💾 Enregistrer**. **Annuler** abandonne les modifications.

### Le bot du chat
Onglet **👥 Public** → **⚙️ Configurer le Bot…** : mots-clés d'urgence, mots interdits (filtre anti-insultes), commandes qui épinglent ou lancent un son.

### Les numéros d'urgence
Onglet **⚙️ Réglages** → volet **🛡️ Sécurité** → **⚙️ Configurer les Numéros d'Urgence…**. Le texte de l'avertissement de sujet sensible se règle au même endroit.

Réglages d'affichage de l'encart, dans le volet **🛡️ Sécurité** :
- **Taille du texte** (60 à 250 %) : agrandit les numéros, les descriptions et le titre.
- **Colonnes** : **Auto** met autant de colonnes que la largeur de l'encart le permet ; 1 à 4 impose le nombre.
- **Descriptions en entier** : la description passe à la ligne au lieu d'être coupée par « … ».
- **Emplacement 16:9** (Gauche, Droite, Bandeau haut) : replace l'encart à cet endroit, à sa taille de départ. Un nouveau clic sur le même bouton remet l'encart en place.

Sur la scène, **étire l'encart par ses bords gauche, droit ou bas**, ou par le coin. Si l'ajustement automatique est activé (Mise en page des scènes), le texte grandit avec le cadre.

### Les jingles
Onglet **🔴 Direct** → bloc **Sons & jingles** → **➕ Ajouter Jingle**, en MP3 ou en vidéo.

Le **volume général** règle tous les jingles d'un coup. Le curseur à côté de chaque jingle règle son volume, de 0 à **200 %**. Un limiteur évite la saturation.

Les jingles sont joués par la **fenêtre de la scène** (16:9 ou 9:16) : si aucune scène n'est ouverte, on n'entend rien. Si les deux sont ouvertes, le son est joué deux fois.

---

## 9. En cas de souci

| Problème | Solution |
| :--- | :--- |
| Les scènes sont vides ou « introuvables » | Vérifie que Live Régie est ouverte, puis recharge la source dans TikTok LIVE Studio. |
| La source `msedge.exe` est **en rouge** dans TikTok | TikTok a perdu la fenêtre de scène : clique sur la source, choisis `STUDIO_LIVE_TIKTOK 9:16` ou `16:9`, puis **Appliquer** (voir §2, pas à pas). |
| Je ne trouve pas ma scène dans la liste des programmes | Elle est sans doute réduite : clique **Afficher la scène** dans la régie. Vérifie aussi que la régie est sur le même format que l'orientation de TikTok (📱 = 9:16, ▭ = 16:9). |
| Le chat ne se connecte pas | Vérifie le pseudo (sans faute) et que tu es bien en live. « Module TikTokLive non installé » : lance `pip install TikTokLive`. |
| « Compte introuvable » | Le pseudo est mal orthographié : corrige-le et reconnecte. |
| Une question s'épingle toute seule | L'option « épingler automatiquement les questions » est activée dans la config du bot. |
| La scène ne change qu'en revenant sur sa fenêtre | Mets Live Régie à jour (2.2.1 ou plus) : la scène est maintenant ouverte dans un Edge dédié qui ne se met pas en veille derrière TikTok. |
| Un raccourci ne marche pas | Une autre application utilise peut-être la même touche. Ferme-la ou utilise le bouton dans la régie. |
| Je veux revenir aux thèmes d'origine | ⚙️ Réglages → Branches du live → **🔄 Rétablir les 4 branches d'origine** → **💾 Enregistrer**. |

---

## 10. Confidentialité

- Les scènes et la régie ne fonctionnent **que sur ton PC** (adresse `127.0.0.1`).
- Les **demandes d'aide** et le **journal** ne sont jamais affichés sur le live, ni envoyés sur GitHub.
- Tes **clés de stream** (onglet 📡 Stream) sont rangées dans `stream_config.json`, sur ton PC uniquement : elles ne sont ni envoyées sur GitHub, ni lisibles par les scènes. Elles sont masquées à l'écran (bouton 👁 Voir pour les afficher) : pense à ne pas les montrer en live.
- L'auto-tappeur (⚙️ Réglages → Comptes TikTok et auto-tappeur) automatise des tapotements : c'est **contraire aux règles de TikTok**, et ton compte peut être restreint si tu t'en sers.
