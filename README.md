# NEON·FORGE

Jeu d'auto-usinage en réseau, mobile d'abord, en Rust. Monde ouvert vu de dessus
(2.5D), tout en géométrie, esthétique néon aux couleurs pastel. Aucun asset externe :
tout est généré par le code.

## Télécharger l'APK

Page de téléchargement : <https://jokogames.com/project-mobile/>. Ouvre-la depuis le
téléphone, télécharge `neonforge.apk` et installe-le (autoriser les « sources
inconnues » la première fois). Les APK sont aussi attachés aux *Releases* du dépôt.
Toutes les versions sont signées avec la même clé de test (`android/dev.keystore`),
donc chaque APK s'installe par-dessus le précédent sans perdre son profil ni ses mondes.

## Jouer

- **Solo** : un serveur tourne dans l'application, uniquement pour toi. Ton monde est
  sauvegardé sur le téléphone.
- **Héberger (réseau local)** : ton téléphone devient le serveur. Les autres, sur le
  même Wi-Fi, le voient dans *Rejoindre* (ou tapent l'adresse affichée en haut de
  ton écran).
- **Rejoindre** : parties trouvées sur le réseau local, ou adresse d'un serveur
  dédié (`192.168.1.20` ou `mon.serveur:7878`).

Écran en portrait. Commandes : joystick tactile (pose le doigt n'importe où et glisse). Sur PC : ZQSD /
WASD / flèches, ou clic-glisser.

À ta première arrivée dans un monde, tu apparais à un point aléatoire, près des
autres joueurs (60 à 160 m d'un joueur connecté ou d'un monument existant), jamais
collé au monument de quelqu'un d'autre. Ce point est marqué par **ton monument
d'origine** : une structure unique, dont la forme et les couleurs viennent de ton
identité. Un faisceau lumineux le rend visible de loin, et une flèche au bord de
l'écran t'y ramène.

## Serveur dédié

```sh
./run.sh --server-only --port 7878 --name "Mon monde" --data ./server-data   # Windows : ./run.ps1 -ServerOnly ...
```

Un serveur = une instance de monde (sauvegardée dans `server-data/world.bin`). Le
binaire Linux est aussi publié avec chaque version. Pour qu'un APK propose un
« Serveur public », définis la variable de dépôt `NEON_DEFAULT_SERVER`
(ex. `ws://mon.serveur:7878`).

## Publier une version

La CI ne tourne que sur un tag `v*`, qui doit correspondre à la version de
`Cargo.toml` (`[workspace.package]`) : vérifications (fmt, clippy, tests), APK,
serveur Linux, Release GitHub, puis mise en ligne de la page de téléchargement.
Voir [docs/deploy.md](docs/deploy.md).

```sh
# après avoir passé la version de Cargo.toml à 0.2.0
git tag v0.2.0 && git push origin v0.2.0
```

## Développement

```powershell
./run.ps1               # le jeu sur PC, en release
./run.ps1 -Debug        # en debug
./run.ps1 -Clients 2    # deux fenêtres, chacune avec son profil
./run.ps1 -ServerOnly   # le serveur dédié seul
./run.ps1 -Test         # les tests
./run.ps1 -Check        # format et clippy, comme la CI
```

Sous Linux et macOS : `./run.sh`, `./run.sh --debug`, `./run.sh --server-only`... Toutes les
options : `./run.ps1 -Help`.

APK en local (SDK + NDK Android requis) :

```sh
cargo install cargo-ndk
cargo ndk -t arm64-v8a -P 26 -o android/app/src/main/jniLibs build --release -p neonforge
gradle -p android assembleRelease   # → android/app/build/outputs/apk/release/
```

Voir [docs/architecture.md](docs/architecture.md).
