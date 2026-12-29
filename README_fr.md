<div align="center">
  <img src="assets/app-icon.png" width="112" height="112" alt="Icône de freemind-rs">
  <h1>freemind-rs</h1>
  <p><strong>Un outil de cartes mentales léger écrit en Rust · Compatible nativement avec FreeMind <code>.mm</code> · Local et hors ligne · Open source MIT</strong></p>
  <p>
    <a href="README.md">简体中文</a> ·
    <a href="README_EN.md">English</a> ·
    <a href="README_ja.md">日本語</a> ·
    <a href="README_ko.md">한국어</a> ·
    <a href="README_zh-TW.md">繁體中文</a> ·
    <a href="README_es.md">Español</a> ·
    <a href="README_ar.md">العربية</a> ·
    <strong>Français</strong> ·
    <a href="README_ru.md">Русский</a> ·
    <a href="README_hi.md">हिन्दी</a> ·
    <a href="README_pt.md">Português</a>
  </p>
  <p>
    <a href="https://github.com/jjoji9600-lang/freemind-rs/actions/workflows/ci.yml"><img src="https://github.com/jjoji9600-lang/freemind-rs/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
    <a href="https://github.com/jjoji9600-lang/freemind-rs/releases/latest"><img src="https://img.shields.io/github/v/release/jjoji9600-lang/freemind-rs?color=1a73e8" alt="Release"></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-green.svg" alt="MIT License"></a>
    <img src="https://img.shields.io/badge/Rust-1.80%2B-orange?logo=rust&logoColor=white" alt="Rust 1.80+">
    <img src="https://img.shields.io/badge/Platforms-Windows%20%7C%20Linux%20%7C%20macOS%20%7C%20Android-6b7280" alt="Plateformes prises en charge">
  </p>
  <img src="assets/screenshot.png" alt="Fenêtre principale de freemind-rs">
</div>

## 🤖 Laissez une IA concevoir votre carte mentale

**Copiez ce prompt dans votre assistant IA pour qu'il conçoive une carte mentale :**

```text
Vous êtes un expert en conception de cartes mentales. Lisez d'abord et suivez strictement la compétence skills/freemind-rs-cli/SKILL.md (https://github.com/jjoji9600-lang/freemind-rs/blob/main/skills/freemind-rs-cli/SKILL.md).

Concevez une carte mentale claire et bien structurée pour le sujet ou le document que je fournis et créez un fichier .mm que FreeMind / freemind-rs peut ouvrir :
1. Dégagez 4 à 7 branches de premier niveau autour du sujet central, chacune avec 2 à 5 sous-points concrets ; utilisez des mots-clés courts plutôt que de longs paragraphes et restez généralement sous 4 niveaux.
2. Organisez le contenu logiquement (quoi / pourquoi / comment / risques et prochaines étapes) et mettez en évidence les points clés avec des couleurs de nœud ou des notes si utile.
3. Enregistrez la carte dans un nouveau fichier .mm encodé en UTF-8 (n'écrasez jamais un fichier existant), nommé d'après le sujet.
4. Procurez-vous le binaire freemind-rs (choisissez la solution disponible) : utilisez en priorité un freemind-rs existant (PATH, répertoire courant, racine du dépôt ou paquet décompressé) ; sinon compilez-le avec `cargo build --release --locked` (sortie dans `target/release/freemind-rs(.exe)`), ou exécutez `python skills/freemind-rs-cli/scripts/fetch_latest_release.py` (ou téléchargez manuellement le paquet de votre plateforme sur https://github.com/jjoji9600-lang/freemind-rs/releases/latest) pour obtenir le dernier binaire publié. Exportez ensuite un aperçu SVG ou PNG (`freemind-rs --export svg|png ...`) et vérifiez un code de sortie 0 ainsi qu'un fichier de sortie existant et non vide ; si aucune solution n'est disponible, affichez directement le XML .mm complet.
5. Terminez par un court résumé de la structure et indiquez les chemins des fichiers .mm et d'aperçu générés.

Mon sujet : <indiquez le sujet, le public et la profondeur souhaitée>
```

> Compétence : [`skills/freemind-rs-cli/SKILL.md`](skills/freemind-rs-cli/SKILL.md) — couvre aussi toutes les options d'export CLI, la sélection de branche, les codes de sortie, la vérification des sorties et l'export par lots.

## ✨ Pourquoi choisir freemind-rs

| Atout | Ce que vous obtenez |
| :--- | :--- |
| ⚡ **Natif et léger** | Un seul exécutable natif construit avec Rust + egui : sans Electron, Java, Node.js ni WebView. Démarrage rapide, taille réduite, faible consommation de ressources. |
| 🧩 **Compatible FreeMind** | Lit et écrit les fichiers `.mm` de FreeMind 0.8 / 0.9 / 1.0+ et Freeplane. Détecte automatiquement UTF-8 / GBK. Conserve couleurs, icônes, notes, texte enrichi, attributs, flèches, clones, nuages et XML inconnu. |
| 🎨 **Pensé aussi pour le chinois** | Rendu net avec les polices système, détection GBK, recherche par pinyin / initiale et normalisation simplifié–traditionnel. L’interface est en chinois simplifié et en anglais ; le README est disponible en 11 langues. |
| 🖼️ **Texte enrichi et images** | Polices, couleurs, gras/italique/souligné, listes, tableaux et images par nœud. Collez directement des captures du presse-papiers ou des fichiers image ; ils sont enregistrés dans `images/` à côté de la carte. |
| 🔒 **Local d’abord, données sûres** | 100 % hors ligne, sans compte ni télémétrie. Écriture atomique, détection des modifications externes, récupération des brouillons, historique des versions, mode lecture seule et verrou d’instance unique. |
| 📦 **Un flux de travail complet** | Onglets, vue partagée, mode Focus, édition de plan dédiée, pliage par niveaux, filtres conditionnels, rechercher/remplacer, palette de commandes, aperçu avant impression et import/export étendus. |

## 🖼️ Galerie

| Texte enrichi et images | Sélecteur d’icônes |
| :---: | :---: |
| ![Texte enrichi et images](assets/rich.png) | ![Sélecteur d’icônes](assets/icon-picker.png) |
| **Éditeur de texte enrichi** | **Plier / déplier d’un niveau** |
| ![Éditeur de texte enrichi](assets/rich-editor.png) | ![Boutons de pliage par niveau](assets/fold-level-buttons.png) |

## ⬇️ Téléchargement

Récupérez la dernière version dans **[Releases](https://github.com/jjoji9600-lang/freemind-rs/releases/latest)**. GitHub Actions compile automatiquement toutes les plateformes à chaque version :

| Plateforme | Fichier | Remarques |
| :--- | :--- | :--- |
| Windows x64 | `freemind-rs-windows-x86_64.zip` | Portable, décompressez et lancez |
| Windows x64 | `freemind-rs-*-windows-x86_64-setup.exe` | Installateur par utilisateur facultatif, sans droits administrateur |
| Linux x64 | `freemind-rs-linux-x86_64.tar.gz` | Portable |
| macOS Apple Silicon | `freemind-rs-macos-arm64.zip` | Portable |
| Android | `freemind-rs-*-android-debug.apk` | Expérimental, signé en mode debug |
| Sommes de contrôle | `SHA256SUMS` | Empreintes SHA-256 de tous les fichiers |

> Les exécutables et l’installateur Windows ne sont pas signés (SmartScreen peut avertir). La version macOS est un binaire non signé (Gatekeeper peut bloquer le premier lancement). L’APK Android est signé en mode debug. Téléchargez depuis Releases et vérifiez avec `SHA256SUMS`.

## 🚀 Démarrage en 30 secondes

1. **Tapez directement** : le nœud racine provisoire « Sujet central » est entièrement remplacé par votre sujet.
2. `Tab` ajoute un enfant, `Enter` ajoute un frère, `Shift+Enter` insère un frère au-dessus. En édition, `Tab` valide aussi le texte et crée un nouvel enfant.
3. Faites glisser un nœud : déposez-le sur le bord supérieur/inférieur d’une cible pour en faire un frère, au centre pour en faire un enfant, ou à gauche/droite de la racine pour changer de branche. Maintenez `Ctrl` pendant le glisser pour copier. Près du bord du canevas, la vue se décale automatiquement.
4. Clic droit sur un nœud ou le canevas vide pour ouvrir le menu complet ; sélectionner un nœud fait apparaître une barre d’actions rapides en bas.
5. `Ctrl+F` recherche, `Ctrl+Shift+P` ouvre la palette de commandes, `F1` affiche tous les raccourcis.

## 🧰 Fonctionnalités principales

### Édition et contenu

- **Canevas et plan synchronisés** : panneau de plan à gauche, éditeur de plan dédié ; sélection multiple, sélection au lasso, couleur / icônes / nuages / suppression par lot.
- **Nœuds en texte enrichi et notes** : polices, couleurs, gras/italique, souligné, barré, liens, listes, tableaux et images ; panneau de notes fixe en bas.
- **Images** : collez des captures d’écran ou des fichiers PNG / JPEG / GIF / WebP / BMP ; ils sont enregistrés dans `images/` à côté de la carte.
- **Recherche, remplacement et filtres** : titre / notes, carte entière / branche courante, regex et casse ; filtres par icône, couleur, heure et attributs avec logique AND / OR.
- **Annuler / Rétablir** : historique détaillé ; les opérations complexes s’annulent en une seule étape.

### Vues et productivité

- **Onglets + vue partagée** : réorganisation par glisser, épinglage, fermeture par clic central ; comparaison côte à côte et copie de nœuds entre cartes par glisser.
- **Mode Focus** : n’importe quel nœud devient racine temporaire, avec fil d’Ariane et `Esc` pour quitter.
- **Pliage par niveaux** : plier / déplier d’un niveau, développer jusqu’aux niveaux 1–4, afficher seulement le chemin courant, restaurer l’état précédent.
- **Mini-carte, grille de points et thèmes** : interface claire / sombre, plusieurs thèmes de carte et couleurs personnalisées.
- **Interactions fluides** : zoom fluide à la molette, défilement automatique au glisser près du bord, ajout rapide au survol, guide de démarrage, notifications toast d’enregistrement/export et mémorisation de la position et de la taille de la fenêtre.

### Fichiers, export et sécurité

- **Fichiers** : enregistrement `.mm` sans perte ; les attributs et éléments XML inconnus sont conservés tels quels et ce qui ne peut l’être est signalé avant l’enregistrement.
- **Import** : `.mm`, OPML, Markdown, JSON, CSV, TXT indenté, HTML structuré, arborescence de dossiers et XMind.
- **Export** : SVG, PDF, PNG, JPEG, HTML autonome hors ligne, Markdown et OPML ; export par lots via `--export` en ligne de commande.
- **Impression** : aperçu, A4 / A3, marges, zoom, pagination ; imprimante système ou impression dans un fichier.
- **Sécurité des données** : écriture atomique, détection des modifications externes et des conflits multi-instances, récupération de brouillons, restauration de versions ; entièrement hors ligne et sans télémétrie.

## 🧩 Compatibilité FreeMind

- Lit et écrit les `.mm` de FreeMind 0.8 / 0.9 / 1.0+ et Freeplane ; enregistre des `.mm` UTF-8 standard que FreeMind / Freeplane ouvrent directement.
- Prend en charge le texte des nœuds, le pliage, la position gauche/droite, les couleurs et arrière-plans, les liens, styles, polices, icônes, nuages, branches, titres et notes en texte enrichi, les attributs et les flèches ; ainsi que `attribute_registry` / `attribute_layout`, `patterns.xml`, `.mmfilter` et les nœuds clonés.
- Détecte automatiquement UTF-8 (avec BOM) et GB18030 / GBK.
- Voir la [matrice de compatibilité](freemind-rs-plan/COMPATIBILITY.md) (en chinois) pour les champs détaillés et les limites connues.

## ⌨️ Raccourcis courants

| Action | Raccourci |
| :--- | :--- |
| Nouveau / Ouvrir / Enregistrer / Enregistrer sous | `Ctrl+N` / `Ctrl+O` / `Ctrl+S` / `Ctrl+Shift+S` |
| Ajouter enfant / frère / frère au-dessus | `Tab` (ou `Insert`) / `Enter` / `Shift+Enter` |
| Modifier le nœud / valider / nouvelle ligne / annuler | `F2` ou double-clic / `Enter` / `Shift+Enter` / `Esc` |
| Rechercher / Rechercher et remplacer / Palette de commandes / Aide | `Ctrl+F` / `Ctrl+H` / `Ctrl+Shift+P` / `F1` |
| Copier / Couper / Coller / Dupliquer une branche | `Ctrl+C` / `Ctrl+X` / `Ctrl+V` / `Ctrl+D` |
| Annuler / Rétablir | `Ctrl+Z` / `Ctrl+Y` |
| Promouvoir / Abaisser | `Alt+←` / `Alt+→` |
| Déplacer un frère vers le haut / le bas | `Alt+↑` / `Alt+↓` |
| Plier / déplier le nœud courant | `Space` |
| Ajuster à la fenêtre / Zoom avant / arrière / 100 % | `Ctrl+Shift+F` / `Ctrl+=` / `Ctrl+-` / `Ctrl+0` |
| Supprimer le nœud / supprimer en gardant les enfants | `Delete` / `Shift+Delete` |

> Sur macOS, utilisez `Cmd` à la place de `Ctrl`. Voir `F1` ou la palette de commandes pour la liste complète et personnalisable des raccourcis.

## 💻 Export en ligne de commande

```bash
freemind-rs --export svg  assets/demo.mm demo.svg
freemind-rs --export pdf  assets/demo.mm demo.pdf --notes-appendix
freemind-rs --export png  assets/demo.mm demo.png --scale 2 --transparent
freemind-rs --export html assets/demo.mm demo.html
```

Prend en charge `svg` / `pdf` / `png` / `jpeg` / `html` / `md` / `opml` sans ouvrir de fenêtre. Exécutez `freemind-rs --help` pour toutes les options.

## 🛠️ Compiler et tester

Nécessite Rust 1.80 ou supérieur.

```bash
git clone https://github.com/jjoji9600-lang/freemind-rs.git
cd freemind-rs

cargo run --release -- assets/demo.mm   # lancer l'application
cargo test                              # plus de 500 tests automatisés
cargo build --release                   # produit target/release/freemind-rs(.exe)
```

- La CI s’exécute sous Windows / Linux / macOS : formatage, Clippy, vérification des fonctionnalités et tests.
- Le workflow Release construit automatiquement le ZIP portable / l’installateur Windows, Linux, macOS Apple Silicon et l’APK debug Android, ainsi que `SHA256SUMS`.
- L’export PDF intègre Noto Sans SC (SIL Open Font License 1.1 ; voir [OFL-NotoSansSC.txt](assets/fonts/OFL-NotoSansSC.txt)). Le projet Android expérimental se trouve dans `android/`.

## 📚 Documentation

- 🤖 AI CLI Skill (English): [skills/freemind-rs-cli/SKILL.md](skills/freemind-rs-cli/SKILL.md)
- [Ancien manuel complet (chinois, archivé)](README_FULL_ZH.md) · [Full archived manual (English)](README_FULL_EN.md)
- [Journal des modifications](freemind-rs-plan/CHANGELOG.md) · [Matrice de compatibilité](freemind-rs-plan/COMPATIBILITY.md) · [Plan de tests](freemind-rs-plan/TEST_PLAN.md)
- [Historique des versions](RELEASES.md) · [RELEASES_EN](RELEASES_EN.md) · [TODO / feuille de route](freemind-rs-TODO.md)

## 📄 Licence

- Code du projet et icônes dessinées par le projet : [MIT License](LICENSE).
- Noto Sans SC intégrée aux exports PDF : [SIL Open Font License 1.1](assets/fonts/OFL-NotoSansSC.txt).
- FreeMind est un projet indépendant. Ce projet n’est pas affilié à FreeMind ; `.mm` est son format public et la compatibilité est implémentée indépendamment.

<div align="center">
  <p><strong>Si freemind-rs vous est utile, pensez à nous laisser une Star ⭐ ou à ouvrir une Issue / PR</strong></p>
  <p><a href="https://github.com/jjoji9600-lang/freemind-rs/releases/latest">Télécharger la dernière version</a> · <a href="README.md">简体中文</a></p>
</div>
