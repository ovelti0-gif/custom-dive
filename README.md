# Custom Dive

**Open-source voice assistant for Windows and Mac.** Speak naturally, and Custom Dive controls your apps, mouse and keyboard with the AI of your choice. *(Français plus bas.)*

**[Download for Windows (64 MB)](https://github.com/ovelti0-gif/custom-dive/raw/main/Custom-Dive-Setup.exe)** · **[Download for Mac, test version (31 MB)](https://github.com/ovelti0-gif/custom-dive/raw/main/Custom-Dive-macOS-arm64.dmg)**

## Install on Windows
1. Download the file and open it. The app is not signed, so Windows may show a warning: choose *More info*, then *Run anyway*, only if the file comes from this page. Keep your antivirus on.
2. Open **Custom Dive** from the desktop and follow the welcome screen. Choose *Download* on the voice page (the speech model is downloaded once and runs on your PC).
3. In Settings, choose your AI (Claude, ChatGPT, Gemini…) and sign in with **your own** account.
4. Say "Sky", then what you want: "Sky, open YouTube". Say "stop" or press **Esc** to stop it.

## Install on Mac
Needs an Apple chip (M1 or later) and macOS 14 or later. The Mac app builds correctly but has not been tried by hand yet: expect small faults.
1. Open the downloaded file and drag **Custom Dive** into *Applications*.
2. Open it. It is not signed by Apple, so macOS blocks it the first time: go to *System Settings > Privacy & Security* and choose *Open Anyway*, only if the file comes from this page.
3. In the same place, allow Custom Dive under *Accessibility*, *Screen Recording* and *Microphone*, then quit it and open it again.
4. Install the voice, choose your AI and sign in, as on Windows.

File check (SHA-256): `7c65c861cb99610c22d4db75ed1495b06ea8404379b3a88eff384e0320e545db`

## Good to know
- It sees your screen and uses your mouse and keyboard. What it needs (your request, what is on the screen) goes to the AI you chose, under its own terms and limits.
- Close what you do not want it to see (bank, private messages).
- To remove it: Windows *Settings > Apps*. Your settings and history stay in `%APPDATA%\BUADive-Computer` until you delete that folder.

File check (SHA-256): `fd1b629edca50ee8b0e532c6030e23777ae4a975109bc9a37cbc2d6c6f941c77`

## Settings
- **Language**: English or French, first line of *Settings > Controls*. It answers in the language you speak.
- **Answer style**: how its answers look on your screen.
- **Updates**: *Settings > Updates* looks for a new version only when you click.

## Build it yourself
Rust (stable) and, for Windows from Linux, `mingw-w64`: `cargo build --release -p buadive-app` on Windows, or `./build-win.sh build --release -p buadive-app`. The program is also the installer: rename it `Custom-Dive-Setup.exe`. On a Mac: `./scripts/package-mac.sh`.

---

# En français

**Assistant vocal open source pour Windows et Mac.** Parle naturellement, et Custom Dive contrôle tes applis, ta souris et ton clavier avec l'IA de ton choix.

**[Télécharger pour Windows (64 Mo)](https://github.com/ovelti0-gif/custom-dive/raw/main/Custom-Dive-Setup.exe)** · **[Télécharger pour Mac, version d'essai (31 Mo)](https://github.com/ovelti0-gif/custom-dive/raw/main/Custom-Dive-macOS-arm64.dmg)**

## Installer sur Windows
1. Télécharge le fichier et ouvre-le. L'appli n'est pas signée, donc Windows peut afficher un avertissement : choisis *Informations complémentaires*, puis *Exécuter quand même*, seulement si le fichier vient de cette page. Garde ton antivirus allumé.
2. Ouvre **Custom Dive** depuis le bureau et suis l'écran de bienvenue. Sur la page de la voix, choisis *Download* (elle se télécharge une fois et fonctionne sur ton PC).
3. Dans les réglages, choisis ton IA (Claude, ChatGPT, Gemini…) et connecte-toi avec **ton propre** compte.
4. Dis « Sky », puis ce que tu veux : « Sky, ouvre YouTube ». Dis « stop » ou appuie sur **Échap** pour l'arrêter.

## Installer sur Mac
Il faut une puce Apple (M1 ou plus récent) et macOS 14 ou plus. L'appli Mac se fabrique bien, mais personne ne l'a encore essayée à la main : il peut y avoir des petits défauts.
1. Ouvre le fichier téléchargé et glisse **Custom Dive** dans *Applications*.
2. Ouvre-la. Elle n'est pas signée par Apple, donc macOS la bloque la première fois : va dans *Réglages Système > Confidentialité et sécurité* et choisis *Ouvrir quand même*, seulement si le fichier vient de cette page.
3. Au même endroit, autorise Custom Dive dans *Accessibilité*, *Enregistrement de l'écran* et *Micro*, puis quitte l'appli et rouvre-la.
4. Installe la voix, choisis ton IA et connecte-toi, comme sur Windows.

Vérification du fichier (SHA-256) : `7c65c861cb99610c22d4db75ed1495b06ea8404379b3a88eff384e0320e545db`

## À savoir
- L'appli voit ton écran et utilise ta souris et ton clavier. Ce dont elle a besoin (ta demande, ce qui est à l'écran) part vers l'IA que tu as choisie.
- Ferme ce que tu ne veux pas lui montrer (banque, messages privés).
- Pour l'enlever : *Paramètres > Applications* de Windows. Tes réglages et l'historique restent dans `%APPDATA%\BUADive-Computer` tant que tu n'effaces pas ce dossier.

Vérification du fichier (SHA-256) : `fd1b629edca50ee8b0e532c6030e23777ae4a975109bc9a37cbc2d6c6f941c77`

## Réglages
- **Langue** : anglais ou français, première ligne de *Settings > Controls*. L'appli démarre en anglais et répond dans la langue que tu parles.
- **Style des réponses** : l'aspect de ses réponses à l'écran.
- **Mises à jour** : l'appli cherche une nouvelle version seulement quand tu cliques.

---

Licences: [LICENSE](LICENSE), [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).
