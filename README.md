# Kotoba Launcher

Gestionnaire et auto-updater des plugins audio open source de [kotoba-audio](https://github.com/kotoba-audio) (Koe, Nami…).
Il installe, met à jour et désinstalle les plugins VST3 depuis leurs GitHub Releases, et se met à jour lui-même.

Windows 10/11 x64 · macOS 10.15+ (Apple Silicon et Intel) · Tauri v2 (Rust + TypeScript).

## Développement

Prérequis : [Node.js 22](https://nodejs.org), [Rust stable](https://rustup.rs) et les
[prérequis Tauri](https://v2.tauri.app/start/prerequisites/) (Windows : Build Tools Visual Studio, WebView2 ; macOS : Xcode Command Line Tools).

```bash
npm ci
npm run tauri dev                  # vraies données GitHub
VITE_MOCK=1 npm run tauri dev      # mode démo : données simulées, aucun fichier modifié
```

PowerShell : `$env:VITE_MOCK=1; npm run tauri dev`.

Tests :

```bash
cd src-tauri
cargo test                                   # tests unitaires
cargo test --test github_live -- --ignored   # bout en bout contre la vraie release de Koe (réseau)
```

`KOTOBA_GITHUB_TOKEN` (facultatif) lève la limite de 60 requêtes/heure de l'API GitHub.

## Publier un plugin pour le launcher

Le launcher liste les dépôts de l'organisation qui portent le topic `vst3`, `vst`, `plugin` ou
`audio-plugin`. Si aucun dépôt n'a de topic, il liste tous ceux qui ont au moins une release publiée
(sauf ce dépôt-ci).

Pour chaque plugin, il lit la **dernière release publiée** (jamais les brouillons ni les pré-releases) et choisit
l'asset du système courant : un `.zip` contenant un bundle `.vst3` (à n'importe quelle profondeur), ou un fichier `.vst3`.
Nommez-le clairement, par exemple `Koe-Windows.zip` et `Koe-macOS.zip` (ou `Koe-macOS-arm64.zip` / `-x64.zip` / `-universal.zip`) : les assets des autres systèmes sont reconnus et ignorés. Sur macOS, le bundle `.vst3` doit être à l'intérieur du zip, avec ses permissions d'exécution.

## Signature des mises à jour (une seule fois)

L'auto-updater n'installe que des mises à jour signées par la clé du projet.

1. Générer la paire de clés (choisissez un mot de passe et conservez-le) :

   ```bash
   npx tauri signer generate -w ~/.tauri/kotoba-launcher.key
   ```

   Cela crée `~/.tauri/kotoba-launcher.key` (privée, **secrète**) et `~/.tauri/kotoba-launcher.key.pub` (publique).

2. Copier le contenu de `kotoba-launcher.key.pub` dans `plugins.updater.pubkey` de `src-tauri/tauri.conf.json`,
   puis commiter.

3. Dans GitHub → `kotoba-audio/Launcher` → **Settings → Secrets and variables → Actions**, créer :

   | Secret | Valeur |
   | --- | --- |
   | `TAURI_SIGNING_PRIVATE_KEY` | contenu complet de `kotoba-launcher.key` |
   | `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | le mot de passe choisi à l'étape 1 |

4. Sauvegarder la clé privée hors de la machine (gestionnaire de mots de passe).
   **Si elle est perdue, les launchers déjà installés ne pourront plus jamais être mis à jour automatiquement.**

## Publier une version du launcher

Chaque push sur `main` publie une release : le workflow **Release** (runners Windows puis macOS) teste, compile, signe et
crée une GitHub Release `vX.Y.Z` avec :

- `Kotoba.Launcher_X.Y.Z_x64-setup.exe` : l'installeur NSIS Windows (installation par utilisateur, sans droits admin) ;
- `Kotoba.Launcher_X.Y.Z_universal.dmg` : l'image disque macOS (Apple Silicon + Intel), à glisser dans Applications ;
- les signatures `.sig` de l'updater ;
- `latest.json`, lu par les launchers installés à l'adresse
  `https://github.com/kotoba-audio/Launcher/releases/latest/download/latest.json`.

Numéro de version : `X.Y` vient de `package.json`, `Z` est le nombre de commits de `main` (calculé par le workflow,
rien à modifier). Pour passer à `0.2.z` ou `1.0.z`, changer `X.Y` dans `package.json` et `src-tauri/Cargo.toml`.

Au démarrage suivant, chaque launcher installé propose la mise à jour en un clic.

## Build local de l'installeur (Windows)

```powershell
npm ci
$env:TAURI_SIGNING_PRIVATE_KEY = Get-Content "$HOME\.tauri\kotoba-launcher.key" -Raw
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = "votre mot de passe"
npm run tauri build
```

Résultat dans `src-tauri\target\release\bundle\nsis\` : `Kotoba Launcher_<version>_x64-setup.exe` et son `.sig`.
Ces deux variables sont obligatoires : `createUpdaterArtifacts` est activé, donc `tauri build` doit signer l'installeur.

## Build local du DMG (macOS)

```bash
npm ci
npm run tauri build -- --bundles app,dmg --config '{"bundle":{"createUpdaterArtifacts":false}}'
```

Résultat dans `src-tauri/target/release/bundle/dmg/`. Sans la clé de l'updater, on désactive `createUpdaterArtifacts`
(sinon exporter `TAURI_SIGNING_PRIVATE_KEY` et son mot de passe comme sous Windows). Ajouter
`--target universal-apple-darwin` (et `rustup target add aarch64-apple-darwin x86_64-apple-darwin`) pour un DMG universel.

## Notes

- **Gatekeeper (macOS)** : l'app est signée ad hoc, sans certificat Apple Developer ni notarisation. Au premier
  lancement : clic droit sur l'app → *Ouvrir*, ou `xattr -dr com.apple.quarantine "/Applications/Kotoba Launcher.app"`.
  Un compte Apple Developer (variables `APPLE_*` de Tauri) supprime cet avertissement.
- **Dossier VST3 (macOS)** : par défaut `~/Library/Audio/Plug-Ins/VST3` (aucun mot de passe requis). Pour
  `/Library/Audio/Plug-Ins/VST3`, il faut que le dossier soit accessible en écriture : l'élévation n'existe que sous Windows.
  Configuration : `~/Library/Application Support/kotoba-launcher/config.json`.
- **SmartScreen** : l'installeur n'est pas signé Authenticode ; Windows affiche « Windows a protégé votre ordinateur »
  au premier lancement (*Informations complémentaires → Exécuter quand même*). Un certificat de signature de code
  supprime cet avertissement.
- **Dossier VST3** : par défaut `C:\Program Files\Common Files\VST3`. Y écrire demande une invite UAC à chaque
  installation ; un dossier modifiable par l'utilisateur l'évite (Paramètres).
- Configuration : `%APPDATA%\kotoba-launcher\config.json` ; registre des plugins installés : `installed.json`.

## Licences

- Kotoba Launcher : [MIT](LICENSE).
- Police [Unageo](https://github.com/RichardSepsi/Unageo) : SIL Open Font License 1.1 (`src/assets/fonts/Unageo-OFL.txt`).
