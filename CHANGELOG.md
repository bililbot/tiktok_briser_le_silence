# Journal des versions — Live Régie

Toutes les évolutions notables de **Live Régie**, la régie compagnon de TikTok LIVE Studio.

Numérotation `MAJEUR.MINEUR.CORRECTIF` :
- **correctif** (`2.1.x`) : corrections de bugs, sans changement de fonctionnement ;
- **mineur** (`2.x.0`) : nouvelles fonctionnalités, compatibles avec les réglages existants ;
- **majeur** (`x.0.0`) : changement qui casse la compatibilité (par exemple d'anciens fichiers de réglages qui ne se lisent plus).

Chaque version est marquée par un tag Git (`v2.1.0`…), ce qui permet d'y revenir à tout moment.

---

## [2.21.0] — 2026-12-19

### Nouveautés
- **🔁 Annonces automatiques** (🔴 Direct) : les annonces cochées passent l'une après l'autre. Le **temps entre deux annonces** et le temps d'affichage se règlent en minutes et secondes. En pause pendant une vidéo seule, le bouclier, ou quand tu affiches ou écris une annonce.
- **🎬 Conducteur du live** (🔴 Direct) : étapes préparées (branche, annonce, vidéo, chrono, jingle, numéros d'urgence), lancées d'un bouton ou avec **F7**. Une vidéo sensible peut être précédée de l'avertissement et suivie des numéros d'urgence.
- **📷 Webcam sur la scène** (🖼️ Contenus) : position, taille, forme (16:9, 9:16, carré, rond), miroir et bord. Éteinte au démarrage de la régie.
- **⬛ TikTok sans TikTok LIVE Studio** (📡 Stream) : carte TikTok et réglage de l'image verticale en un clic, pour les comptes à qui TikTok donne une clé de stream.
- **🎙️ Baisser la musique quand je parle** (📡 Stream → Sources du son) : dans le Stream, les programmes marqués 🎵 descendent pendant que tu parles.
- **🔊 Volume général des jingles**, et **Ctrl + Maj + 1 à 9** pour lancer les 9 premiers.

## [2.20.2] — 2026-12-19

### Corrections
- **🔊 Jingles trop faibles** : les sons intégrés, les MP3 et les jingles vidéo sont joués plus fort au même réglage, avec un limiteur contre la saturation. Le curseur de chaque jingle monte maintenant jusqu'à **200 %**.

## [2.20.1] — 2026-12-19

### Corrections
- **🔊 Jingles et sons muets** : après l'ouverture d'une scène, Edge bloquait le son tant que personne n'avait cliqué dedans. Les scènes s'ouvrent maintenant avec le son autorisé.
- **🚨 Sirène** et **📢 Airhorn** (boutons rapides) ne jouaient rien : ils ont maintenant chacun leur son.
- **Commandes du chat** (`!alerte`, `!soutien`…) : elles pouvaient rejouer le dernier jingle lancé au lieu du bon.

## [2.20.0] — 2026-12-14

### Nouveautés
- **🎚️ Sources du son du Stream** (📡 Stream) : chaque programme qui fait du son apparaît tout seul (Spotify, navigateur, TikTok LIVE Studio, scènes de la régie…), avec un indicateur de niveau. Tu choisis ce qui part, le **volume de chaque source** (et du micro), et ce qui est de la 🎵 musique. Les réglages marchent pendant la diffusion.
- **🎵🚫 Sans musique** sur chaque carte de plateforme : par exemple YouTube sans Spotify (droits d'auteur), Twitch avec. Une seule image encodée ; deux sons seulement si besoin.

### Changements
- Le Stream n'envoie plus tout le son du PC : seulement le micro et les programmes cochés. Les sons de Windows (notifications) ne partent plus.

## [2.19.1] — 2026-12-14

### Corrections
- **🎯 Recadrage automatique du Stream en mode « Invités multiples »** : l'image du live (toi en haut, les cases des invités en bas) est presque carrée. La régie ne cherchait qu'une image 16:9 ou 9:16 et envoyait donc tout TikTok LIVE Studio. Elle accepte maintenant toute forme entre 9:16 et 16:9.

## [2.19.0] — 2026-12-10

### Nouveautés
- **💬 Chats de Twitch et YouTube dans la régie** (📡 Stream → Chats des plateformes). Les messages arrivent dans le chat de la régie avec une pastille 🟪 / 🟥 et passent par les mêmes outils que TikTok : demandes d'aide, filtre anti-insultes, questions, épinglage, jukebox. Lecture seule.
  - Twitch : le nom de la chaîne suffit, sans compte.
  - YouTube : API officielle, avec ta clé d'API gratuite (aide pas à pas dans la régie). Lecture toutes les 10 s pour tenir dans le quota gratuit.
  - Kick : pas encore possible (pas d'accès officiel au chat).

## [2.18.1] — 2026-12-10

### Corrections
- **🎯 Recadrage automatique du Stream** : l'image du live n'était plus trouvée quand la scène montrait un encart au fond uni (comme « DÉBAT ») en même temps que le rond de la caméra, et la plateforme recevait tout TikTok LIVE Studio. La régie essaie maintenant chaque paire de bords possible et garde le premier cadre 16:9 ou 9:16 complet.

## [2.18.0] — 2026-12-09

### Nouveautés
- **📡 Multistream : Kick, Facebook, Twitch… en plus de YouTube.** Toutes les plateformes préparées sont maintenant diffusées, et plus seulement YouTube.
  - **Diffuser sur :** (bloc « Diffusion ») : coche une seule plateforme ou plusieurs pour chaque direct. Le bouton nomme les plateformes cochées. Une plateforme incomplète est grisée.
  - La même image part partout. Si une plateforme refuse (clé périmée), les autres continuent.
  - **Réglages conseillés par chaque plateforme**, affichés sur sa carte et appliqués d'office : H.264 High, débit constant, une image clé toutes les 2 s, son AAC 48 kHz. Le débit reste sous la limite de la plateforme cochée la plus exigeante (Kick 8 000 kbit/s, son Facebook 256 kbit/s), avec un message.
  - Aide pour trouver le serveur et la clé de Kick et de Facebook (clé permanente conseillée).

## [2.17.1] — 2026-12-09

### Corrections
- **📡 Stream → Plateformes** : changer la plateforme d'une carte (YouTube → Kick…) n'écrase plus le serveur et la clé. Chaque carte retient ceux de chaque plateforme et les remet quand on revient dessus.

## [2.17.0] — 2026-12-09

### Nouveautés
- **🎯 Recadrage automatique du Stream** (📡 Stream → bloc « Image et son », coché d'office) : la régie trouve l'image du live dans TikTok LIVE Studio et n'envoie qu'elle à YouTube, sans les menus, le chat ni les boutons.
  - Recherche à chaque **📸 Aperçu** et à chaque lancement de la diffusion : ça marche même si la fenêtre de TikTok LIVE Studio a été agrandie ou déplacée.
  - Le cadre trouvé s'affiche en vert ; si rien n'est trouvé (message orange), le recadrage à la main sert.

## [2.16.0] — 2026-12-07

### Nouveautés
- **🎯 Cadrer tout seul sur les paroles** (volet 🎤 Paroles Spotify, coché d'office) : la régie trouve les paroles dans la fenêtre de Spotify et n'envoie qu'elles sur le live, sans les menus ni la pochette.
  - Ça marche avec le bloc « Paroles » du panneau de droite comme avec la vue des paroles agrandie (toute la fenêtre est alors prise, moins sa bordure).
  - Si les paroles bougent (panneau qui défile, fenêtre agrandie), le cadre suit en une ou deux secondes.
  - L'encart se cache tout seul sur le live quand il n'y a pas de paroles à montrer (morceau sans paroles, ou paroles plus visibles dans Spotify depuis quelques secondes), et revient avec elles.
- Le recadrage à la main reste possible (case décochée) et va maintenant jusqu'à 95 % de chaque côté.

## [2.15.0] — 2026-12-07

### Nouveautés
- **🎤 Paroles Spotify** (onglet 🖼️ Contenus, et 🟢 En cours quand il est affiché) : la vue Paroles de Spotify apparaît dans un encart des scènes 16:9 et 9:16. La ligne chantée suit la musique, puisque c'est Spotify qui l'affiche.
  - **👁️ Afficher sur le live** ou **F6** ;
  - **✂️ Recadrage** en % pour ne garder que les paroles, avec un **aperçu** dans la régie ;
  - **opacité** et **coins arrondis** ;
  - l'encart se place et se redimensionne sur la scène comme les autres, et se cache pendant une vidéo en « vidéo seule ».
- La capture (FFmpeg, comme le stream YouTube) ne tourne que pendant que l'encart est affiché. Spotify peut rester derrière les autres fenêtres. S'il est réduit, la régie le réaffiche sans lui donner le focus.

## [2.14.0] — 2026-12-07

### Nouveautés
- **📃 Playlists de la chaîne** (bloc 📺 Mes chaînes et playlists YouTube) : pour une chaîne enregistrée, la régie vérifie si elle a des playlists publiques. Elle affiche « ✅ N playlists publiques » avec leur liste, ou « ❌ aucune playlist publique ».
  - **➕ Enregistrer** : la playlist rejoint tes chaînes, en puce 📃 ;
  - **👁 Voir** : ses vidéos, sans l'enregistrer ;
  - **🗑️ Supprimer** (avec confirmation) : la retire de tes playlists.
- **Ajout d'une playlist par son lien**, même d'une autre chaîne : le bouton devient « ➕ Ajouter la playlist ».
- **Lecture enchaînée** : « ▶ Lire toute la playlist », ou « ▶ Sur le live » à partir d'une vidéo. La suivante part toute seule à la fin de chaque vidéo, même régie réduite. Une barre de playlist apparaît dans le bloc des chaînes et dans 🟢 En cours : ⏮ ⏭, 🔁 boucle, 🔀 aléatoire, ⏹ arrêter.
- Une vidéo qui ne peut pas être intégrée est sautée automatiquement pendant une playlist.
- Les vidéos de playlist affichent leur durée ; la recherche 🔍 couvre aussi les playlists.

### Limites connues
- Environ 100 vidéos par playlist, et environ 30 playlists affichées par chaîne.
- Les playlists privées et les Mix automatiques ne peuvent pas être lus.

## [2.13.0] — 2026-12-07

### Nouveautés
- **Choix rapide des annonces** : une tuile par annonce gardée, en haut du bloc Annonce et dans le nouveau bloc **📢 ANNONCES RAPIDES** de l'onglet 🔴 Direct. Un clic affiche l'annonce (elle remplace celle qui est à l'écran), un 2e clic la retire. L'annonce à l'écran est en vert avec 🔴.
- **Maj+F1 à Maj+F5** affichent ou retirent les annonces 1 à 5 de la liste, même régie réduite.
- **📜 Défilement du texte**, gardé avec chaque annonce : **↔ Bandeau** (une ligne qui passe de droite à gauche, en boucle) ou **↕ Générique** (le texte monte doucement). Vitesse lente, moyenne ou rapide, et option « seulement si le texte ne tient pas » (cochée par défaut). Marche sur les scènes 16:9 et 9:16.
- **Bandeau d'état** au-dessus du cadre : « 📌 Annonce n°2 de ta liste », « ✏️ Tu modifies l'annonce n°2 » ou « 🆕 Nouvelle annonce, pas encore gardée ».
- **✏️ Remplacer l'annonce n°X** : enregistre tes modifications à la place de l'annonce chargée, sans créer de doublon. « 💾 Garder en mémoire » devient **💾 Enregistrer comme nouvelle annonce**.
- Dans la liste : numéros et raccourcis, **⬆ ⬇** pour changer l'ordre, **📄** pour dupliquer, **⏹ Retirer** pour l'annonce à l'écran.

### Corrections
- **Plus de perte des réglages au démarrage** : si `live_state.json` était abîmé (par exemple après une coupure pendant une écriture), la régie repartait de zéro et écrasait le fichier et sa copie une seconde plus tard, annonces gardées comprises. Désormais :
  - les fichiers d'état sont écrits dans une copie temporaire, puis renommés, donc jamais à moitié écrits ;
  - au démarrage, la régie se rabat sur la copie `studio_preferences.json`, puis sur `live_state.json.bak` (dernier état lisible) ;
  - un fichier illisible est gardé à part (`live_state_illisible_<date>.json`) au lieu d'être écrasé.
- **🗑️ n'efface plus définitivement au premier clic** : **↩️ Annuler la suppression** remet l'annonce à sa place pendant 10 secondes.
- **📝 Charger ne fait plus perdre un texte en cours** : s'il n'était pas gardé, **↩️ Récupérer le brouillon** le remet dans le cadre.

## [2.12.0] — 2026-12-07

### Nouveautés
- **🖥️ Plein cadre TikTok** (barre du haut, scène 16:9) : un clic met la scène en plein écran, sans barre de titre et à la taille exacte de l'écran (1920×1080), puis la place derrière tes fenêtres. TikTok LIVE Studio la capture alors comme un écran entier, sans recadrage, et ton écran reste utilisable. Le bouton passe à « 🖥️ Plein cadre ✓ » ; un second clic remet la fenêtre normale.
  - Une scène 9:16 ne peut pas remplir un écran horizontal : le bouton est grisé dans ce format.
  - Si la scène est rouverte (changement de format, redémarrage de la régie), clique de nouveau sur le bouton.

## [2.11.0] — 2026-12-07

### Nouveautés
- **⏸ Pause / ▶ Reprendre** : un gros bouton sous « Afficher la vidéo » dès qu'une vidéo est sur le live, pour YouTube comme pour les fichiers. Il apparaît aussi dans l'onglet 🟢 En cours et sur la vidéo en cours dans 📺 Mes chaînes YouTube.
- **🎬 Vidéo seule à l'écran** (volet 🎞️ Pendant la vidéo, coché par défaut) : pendant la lecture, la vidéo reste centrée et **rien d'autre n'apparaît sur la scène**, ni les encarts déjà affichés, ni ceux qui surgiraient (remerciements, chrono, jingles vidéo). Tout réapparaît quand la vidéo s'arrête ou se termine. Le **bouclier anti-raid** reste toujours visible. Décoche l'option pour choisir toi-même les encarts à cacher.

## [2.10.0] — 2026-12-07

### Nouveautés
- **📺 Mes chaînes YouTube** (onglet 🖼️ Contenus, sous le bloc Vidéo) :
  - ajoute une chaîne avec son @pseudo, son nom ou son adresse ;
  - ses vidéos s'affichent en liste, avec miniature, titre et date ;
  - **▶ Sur le live** lance une vidéo sur la scène ; **📋 Charger** la prépare sans l'afficher ;
  - une **recherche** fonctionne dans toutes les chaînes, et la **⭐** met une vidéo dans tes favoris ;
  - les listes s'actualisent à l'ouverture de la régie ou avec 🔄. Les nouvelles vidéos s'ajoutent aux anciennes, jusqu'à 60 par chaîne.
  - Les vidéos viennent du flux public de YouTube : pas de compte ni de clé à créer, rien à installer.
- **🎞️ Pendant la vidéo** (dans le bloc Vidéo) :
  - les scènes passent à une **disposition spéciale** le temps de la vidéo, par défaut la vidéo en grand au centre ;
  - **quand la vidéo s'arrête ou se termine, chaque encart reprend sa place d'avant** ;
  - déplace les encarts sur la scène pendant une vidéo : la régie retient cette disposition pour les vidéos suivantes. Le bouton « ↺ Disposition vidéo par défaut » l'oublie ;
  - tu peux cocher des encarts à **masquer pendant la vidéo** (annonce, question épinglée, presse, lecteur musique…) : ils réapparaissent après ;
  - **une vidéo terminée est retirée du live toute seule**, YouTube ou fichier, sauf si « Boucle » est cochée.
- La vidéo YouTube lancée depuis la liste affiche son vrai titre sur la scène.

### Corrections
- Les images s'affichent dans la régie. Elles ne se chargeaient pas, ce qui empêchait aussi l'aperçu de la capture de l'onglet 📡 Stream (2.9.0).

## [2.9.0] — 2026-12-07

### Nouveautés
- **Diffusion sur YouTube depuis la régie, sans OBS** (onglet 📡 Stream, bloc « 🔴 Diffusion ») :
  - l'image envoyée est celle de la **fenêtre TikTok LIVE Studio**, capturée même quand elle est cachée derrière d'autres fenêtres (ou, au choix, une scène de la régie) ;
  - le son est celui du **micro** et du **PC**, tels que réglés par défaut dans Windows ;
  - un bouton **▶ Diffuser sur YouTube** / **⏹ Arrêter**, avec la durée, le débit et les images par seconde, et un voyant **🔴 YouTube** dans la barre du haut ;
  - **📸 Aperçu de la capture**, et un **recadrage** en pixels pour ne garder que l'aperçu du live de TikTok LIVE Studio ;
  - le moteur utilisé est FFmpeg (8 ou plus), détecté tout seul sur le PC ;
  - si la fenêtre capturée est réduite, la régie la réaffiche, car une fenêtre réduite ne donne plus d'image.
- Les autres plateformes (Kick, Facebook, Twitch) peuvent déjà être préparées, mais seule YouTube est diffusée pour l'instant.

### Corrections
- Le bouton **TikTok Studio** réaffiche bien la fenêtre quand elle est réduite. TikTok LIVE Studio ignorait la commande utilisée jusque-là.
- La régie reconnaît la bonne fenêtre de TikTok LIVE Studio, qui crée aussi des fenêtres invisibles portant le même nom.

## [2.8.0] — 2026-12-07

### Nouveautés
- **Bouton « 🚀 Lancer TikTok Studio »** dans la barre du haut : ouvre TikTok LIVE Studio. S'il est déjà ouvert, le bouton devient « 🎬 TikTok Studio » et ramène sa fenêtre au premier plan (en la réaffichant si elle était réduite).
- **Nouvel onglet « 📡 Stream »** pour configurer tout ce qui touche au stream :
  - **TikTok LIVE Studio** : chemin du programme (détecté tout seul, modifiable avec « Parcourir ») et option pour l'ouvrir en même temps que la régie ;
  - **Multistream** : tes plateformes (Kick, Facebook, YouTube, Twitch ou autre), chacune avec son serveur et sa clé de stream. Les clés sont masquées à l'écran, et l'endroit où les trouver est indiqué pour chaque plateforme ;
  - **Image et son** : image capturée, mise en page, définition, images par seconde, débits, encodeur, micro et son du PC, avec une estimation du débit d'envoi nécessaire ;
  - **FFmpeg** : emplacement du moteur de diffusion.
  - La diffusion vers les autres plateformes arrive dans une prochaine version : cet onglet sert à tout préparer.

### Confidentialité
- Les réglages du stream, dont les clés, sont rangés dans `stream_config.json`, sur ton PC uniquement. Ce fichier est ignoré par Git, et les clés ne passent jamais par les scènes.

## [2.7.3] — 2026-12-06

### Améliorations
- **Fermer la régie ferme toutes ses fenêtres** : la scène (9:16 ou 16:9), la revue de presse, les numéros d'urgence et la boîte à musique. Seules les fenêtres ouvertes par la régie sont fermées ; tes autres fenêtres de navigateur ne sont pas touchées.

## [2.7.2] — 2026-12-06

### Améliorations
- **Annonces en mémoire plus faciles à trouver.** Un encadré **📚 MES ANNONCES EN MÉMOIRE (n)** est toujours visible sous le texte de l'annonce, avec une explication tant qu'il est vide.
  - Le bouton s'appelle maintenant **💾 Garder en mémoire** ; il indique « ✅ déjà en mémoire » quand l'annonce y est déjà.
  - Nouveau bouton **➕ Nouvelle annonce** : vide le titre et le texte pour en écrire une autre, et masque l'encart pendant que tu écris.

## [2.7.1] — 2026-12-06

### Améliorations
- **Tous les boutons sont accessibles sans agrandir la fenêtre.** Quand la régie est étroite, les rangées de boutons et de réglages passent à la ligne au lieu de déborder hors du cadre ou par-dessus les titres.
  - Les onglets se rangent sur 2 lignes de 3.
  - Les boutons rapides se rangent sur 2 lignes de 3, et les branches 2 par ligne.
- Bouton de l'annonce raccourci : « 👁️ AFFICHÉE (clic : masquer) » / « 👁️ AFFICHER SUR LE LIVE ».

## [2.7.0] — 2026-12-06

### Nouveautés
- **Nouvel onglet 🟢 En cours**, en premier. Il réunit tout ce qui est utilisé en ce moment et se met à jour tout seul : un outil apparaît dès que tu l'utilises et disparaît quand tu l'arrêtes. Le nombre d'outils actifs s'affiche sur l'onglet, par exemple « 🟢 En cours (3) ».
  - L'annonce, la vidéo, le chrono, les numéros d'urgence et l'avertissement y sont en entier, utilisables directement.
  - La revue de presse, la question épinglée, le sondage, la jauge de likes, le jukebox, le lecteur musique et le bouclier ont une carte avec un bouton pour les arrêter et un bouton **↗ Ouvrir l'outil**.
- **Annonces gardées en mémoire.** Dans l'encart 📢 Annonce, **💾 Garder cette annonce** ajoute le titre et le texte à une liste. Chaque annonce gardée se remet d'un clic : **📢 Afficher** (dans l'encart et sur le live) ou **📝 Charger** (dans l'encart seulement). **🗑️** la retire. La liste est conservée d'un lancement à l'autre.

## [2.6.1] — 2026-12-04

### Améliorations
- **Barres de son boostées** : elles montent nettement plus haut (boost de 180 % par défaut), tout en gardant la différence entre les passages calmes et les temps forts.
- Nouveau réglage **📊 Barres de son, boost** (100 à 400 %) dans l'encart « Musique détectée sur le PC », appliqué en direct sur les scènes.

## [2.6.0] — 2026-12-04

### Nouveautés
- **Vraies barres de son dans le lecteur musique des scènes.** La régie écoute le son qui sort du PC (Spotify, YouTube…) et le découpe en 28 bandes, des basses à gauche aux aigus à droite. Les barres suivent maintenant réellement la musique, environ 30 fois par seconde, au lieu d'une vague décorative qui grandissait avec le volume.
  - **Gain automatique** : les barres restent vivantes même quand le volume est bas.
  - Quand rien ne sort du PC (voix au micro seulement), l'ancienne animation reprend.
- **Titre et artiste plus réactifs.** Le morceau en cours est vérifié toutes les 200 ms (au lieu de 600 ms) et la scène le met à jour dès qu'il change, en moins d'une demi-seconde.

## [2.5.2] — 2026-11-16

### Corrections
- **Traduction des sous-titres YouTube refusée.** YouTube bloquait sa traduction et le module `deep-translator` recevait « trop de demandes » dès la première : les vidéos en anglais restaient en anglais.
  - La traduction passe maintenant par une **autre adresse de Google Traduction**, qui fonctionne sans rien installer (`deep-translator` reste un repli facultatif).
  - Chaque sous-titre garde sa propre traduction, donc son minutage ; si Google regroupe des lignes, le paquet est redécoupé et retraduit.

## [2.5.1] — 2026-11-06

### Corrections
- **Sous-titres en anglais alors que « fr » était demandé.** La vidéo n'avait que des sous-titres anglais : le français venait de la traduction automatique de YouTube, qui a marché une fois puis a été refusée. La régie retombait alors en silence sur l'anglais.
  - Le témoin passe en **⚠️ orange** et explique pourquoi quand la langue n'est pas celle demandée.
  - **Nouvel essai automatique toutes les 5 minutes** ; les sous-titres déjà affichés restent en attendant.
  - Si YouTube refuse sa traduction, essai de **Google Traduction** (module facultatif `deep-translator`).
  - Une traduction réussie est **gardée en mémoire** (`cache_sous_titres/`) : plus besoin de la redemander à chaque redémarrage.
  - Bouton **🔄 Recharger** à côté du témoin.

## [2.5.0] — 2026-11-06

### Nouveautés
- **Boutons « Lecteur » et « Barre »** dans la rangée des boutons rapides : masquer ou réafficher le lecteur musique (pochette, titre, artiste) et la petite barre d'infos en bas des scènes 9:16 et 16:9. Le choix est gardé d'un live à l'autre. Avant, le lecteur ne pouvait pas être masqué, et la barre seulement depuis la scène, sans que ce soit retenu.

## [2.4.0] — 2026-11-06

### Sous-titres des vidéos
- **Encart « Sous-titres »** sur les scènes 9:16 et 16:9 : gros caractères, déplaçable et étirable ; le texte grandit avec la largeur de l'encart. Il s'efface entre deux phrases.
- **Trois affichages** dans l'onglet 🖼️ Contenus :
  - 🎬 vidéo seule ;
  - 🎬 vidéo + sous-titres ;
  - 🔊 **son + sous-titres** : l'image est cachée, le son continue, l'encart affiche « 🔊 En écoute ».
- **Vidéos YouTube** : sous-titres récupérés automatiquement (module `youtube-transcript-api`, à installer une fois), dans la langue choisie, sinon dans la langue parlée de la vidéo.
- **Vidéos de ton PC** : fichier `.srt` ou `.vtt` du même nom posé à côté de la vidéo.
- **Témoin** dans la régie : sous-titres trouvés, absents ou refusés par YouTube, dès que la vidéo est choisie.

### Améliorations
- Les boutons lecture / pause, ±10 s et recommencer pilotent maintenant aussi les vidéos YouTube (ils n'agissaient que sur les fichiers).

## [2.3.0] — 2026-11-06

### Numéros d'urgence
- **L'encart s'étire maintenant vers la gauche et la droite en 16:9.** Les emplacements « Gauche », « Droite » et « Bandeau » étaient imposés en force, avec une largeur limitée à 380 px, et annulaient le redimensionnement à la souris. Ce ne sont plus que des positions de départ ; un clic sur l'un de ces boutons replace l'encart.
- **Nouveaux réglages** (volet 🛡️ Sécurité et fenêtre de configuration) :
  - taille du texte jusqu'à **250 %** (au lieu de 160 %), titre compris ;
  - nombre de **colonnes** : Auto, 1, 2, 3 ou 4 ;
  - **descriptions en entier** : retour à la ligne au lieu de « … » (activé par défaut).
- En 16:9, le nombre de colonnes s'adapte automatiquement à la largeur de l'encart.

## [2.2.2] — 2026-11-06

### Corrections
- **Le chat ne se reconnectait plus après un redémarrage de la régie.** La régie arrête le pont chat à sa fermeture, pour éviter les doublons, mais ne le relançait pas.
  - Elle **se connecte maintenant automatiquement au démarrage** dès qu'un pseudo est renseigné. Sans live en cours, elle réessaie toutes les 30 s.
- **Le voyant « ○ Chat »** de la barre du haut est cliquable : un clic lance la connexion.
- **Pas de pont en double après un plantage :** le numéro de processus du pont est noté dans `chat_bridge.pid`. Au démarrage, un ancien pont encore actif est arrêté, après avoir vérifié que c'est bien un Python.
- Le pseudo du chat est vide par défaut sur une nouvelle installation (il valait « Et si ... »).

## [2.2.1] — 2026-11-06

### Corrections
- **La scène ne se mettait plus à jour quand elle était cachée derrière TikTok LIVE Studio.** Par exemple, un changement de branche (F9 à F11) n'apparaissait qu'en revenant sur la fenêtre de scène.
  - Cause : Edge, déjà lancé en arrière-plan (démarrage rapide de Windows), ouvrait la scène dans son processus existant et **ignorait les options anti-veille**. La page cachée se mettait donc en veille.
  - Correctif : les scènes, la fenêtre presse et la fenêtre urgences s'ouvrent maintenant dans un **Edge dédié** (profil `edge_scene_profile/`), qui applique réellement ces options. Ton Edge habituel n'est pas touché.

## [2.2.0] — 2026-11-06

### Interface réorganisée
- **5 onglets rangés selon le moment d'utilisation**, au lieu de 7 onglets thématiques :
  - **🔴 Direct** : chrono de débat, branche active, textes de la scène, sons et jingles ;
  - **🖼️ Contenus** : vidéo (YouTube ou fichiers, préréglages YouTube en volet), annonce, revue de presse, musique détectée ;
  - **👥 Public** : chat et questions épinglées, jukebox, sondages, jauge de likes ;
  - **📝 Bilan** : demandes d'aide, journal du live ;
  - **⚙️ Réglages** : volets repliables Branches, Mise en page des scènes, Sécurité (numéros d'urgence, avertissement), Remerciements, Comptes TikTok et auto-tappeur.
- **Voyants dans la barre du haut** :
  - **● / ○ Chat** indique l'état de la connexion ;
  - **🆘 N** compte les demandes d'aide à traiter ; un clic ouvre le Bilan.
- **Plus de doublons** : l'encart d'annonce, présent à la fois dans Régie et dans Bannières, n'apparaît plus qu'une fois. Le lecteur vidéo et l'onglet YouTube sont réunis dans Contenus.
- **Plus de numéros de section** (1, 4, [4], 2, 3, 5…), et des titres qui disent ce que fait chaque bloc.

### Corrections
- Le statut du chat chevauchait le bouton « Configurer le Bot ». Il s'affichait aussi en **vert** quand il était « Déconnecté », parce que le mot contient « connect ».
- Les boutons d'onglets, de branches et de bascules débordaient à droite de la fenêtre (l'espacement entre boutons n'était pas compté).

## [2.1.3] — 2026-11-06

### Corrections
- **La scène 16:9 disparaissait de la liste des fenêtres de TikTok LIVE Studio.** Elle s'ouvrait en plein écran et recouvrait TikTok ; on la réduisait, et une fenêtre réduite ne peut plus être capturée.
  - Elle n'est plus en plein écran : la régie la place et la dimensionne elle-même à 80 % de l'écran, car Edge ignore la taille demandée quand il tourne déjà en arrière-plan. La scène 9:16 est placée de la même façon.
  - La régie affiche un bandeau « La scène est réduite », avec un bouton **Afficher la scène**.
- **Les deux scènes portaient le même nom de fenêtre.** Elles s'appellent maintenant `STUDIO_LIVE_TIKTOK 9:16` et `STUDIO_LIVE_TIKTOK 16:9`, et se distinguent dans la liste des fenêtres.

## [2.1.2] — 2026-11-06

### Améliorations
- **Le contenu des encarts s'adapte à leur taille.** L'annonce, les numéros d'urgence, l'avertissement et la question épinglée prennent automatiquement la plus grande taille qui tient dans le cadre, recalculée pendant le redimensionnement et quand le texte change.
  - La grille des numéros d'urgence choisit seule son nombre de colonnes.
  - Réglable dans Préférences → « Mise en page des scènes » (case à cocher).
- **La vidéo remplit son encart** quand on lui donne une hauteur, en mode « Cadre entier » ou « Remplir ».
- **Mise en page enregistrée par la régie** (position, largeur **et hauteur** de chaque encart, pour chaque format). Elle est identique dans TikTok LIVE Studio, OBS et le navigateur, et résiste aux relances et au vidage du cache. Elle se réinitialise depuis la régie.

### Corrections
- La hauteur des encarts n'était pas sauvegardée en 16:9.
- Déplacer un encart effaçait la position enregistrée des encarts masqués à ce moment-là.

## [2.1.1] — 2026-11-06

### Corrections
- **Jingle vidéo rejoué et figé au milieu de l'écran** :
  - à chaque relance de l'appli, ou à chaque rechargement d'une scène, le dernier jingle était rejoué. Les scènes notent maintenant le dernier jingle existant sans le jouer ;
  - une vidéo de jingle restait affichée si le navigateur refusait sa lecture. Elle est maintenant toujours masquée : à la fin, en cas d'erreur, ou au plus tard à sa durée + 1 s (60 s si la durée est inconnue). Si le son est refusé, elle est lue sans son au lieu de rester bloquée.

## [2.1.0] — 2026-11-06

Première version sous le nom **Live Régie**, avec son logo.

### Nouveautés
- **Nom et logo** : « Live Régie ». Le logo (console de régie + point rouge « en direct ») est intégré aux exe, à la fenêtre et au raccourci de lancement `Live Régie.lnk`. Le numéro de version est affiché en haut de la régie.
- **Branches configurables** (`branches.json`) : nom des boutons, couleurs, étiquette, titre, sujet, sous-titre, mode du bandeau, urgences automatiques et fonds 9:16 / 16:9, modifiables dans l'onglet Préférences. On peut aussi ajouter, réordonner et supprimer des branches.
  - Un seul sélecteur de branches (rangée du haut + mode mini).
  - F9 / F10 / F11 sélectionnent les 3 premières branches.
  - Les scènes suivent la config sans modifier le HTML.
- **Bouclier anti-raid** (F8) : écran de pause opaque sur les scènes ; jingles et épinglages du chat gelés.
- **Chrono de débat** : 1 / 3 / 5 min, +30 s, pause. Pastille sur les scènes (orange à 30 s, rouge à 15 s) et gong à la fin.
- **Remerciements automatiques** : bulle « Merci @pseudo » pour les cadeaux (une seule par série), les partages et les follows.
- **Raccourcis F1 à F4** : sirène, épingler la dernière question, numéros d'urgence, encart d'annonce.
- **File privée des demandes d'aide** : chaque message contenant un mot-clé d'urgence est noté pour recontacter la personne après le live, même s'il contient une insulte. Cette file n'est jamais affichée sur les scènes.
- **Journal du live** : chiffres et chronologie, exportés en Markdown dans `journaux/` avec « Terminer le live ».
- **Reconnexion automatique du chat** : nouvelle tentative après 5 à 60 s ; attente si le compte n'est pas encore en live ; arrêt si la régie est fermée.

### Corrections
- L'onglet **Bannières** (encart d'annonce, bandeau d'avertissement, configuration des numéros d'urgence) n'était plus accessible : il est de retour dans la barre d'onglets.
- Les emojis s'affichaient en `□` dans la régie.
- La branche Chill reprenait les textes de la branche Musique, et son bouton portait une étiquette `[F8]` erronée.
- Les raccourcis clavier pouvaient manquer un appui bref, ou ne plus marcher quand la régie était réduite.
- Le pont chat était lancé en double à chaque clic sur « Connecter », ce qui faisait arriver chaque commentaire en double.
- La jauge de likes de l'auto-tappeur montait sans clic réel.
- La scène 9:16 plantait au changement de format.

### Fiabilité et sécurité
- Sauvegarde de l'état au plus une fois par seconde, au lieu de 4 fichiers à chaque changement.
- Plus aucun chemin `C:\laragon\…` codé en dur : l'appli et son lanceur fonctionnent depuis n'importe quel dossier.
- La route `/assets/` refuse les chemins qui sortent du dossier, et sert WEBP et GIF avec le bon type.
- Les demandes d'aide et le journal sont retirés de `/state`, lisible par n'importe quelle page web locale.

## [2.0.0] — avant 2026-11-06

Version d'origine (« Télécommande Rust — Briser le Silence ») : régie egui, serveur local, scènes 9:16 / 16:9, revue de presse, YouTube, sondages, jingles, pont chat TikTok.
