# Déploiement

Le jeu est publié sous forme d'une page de téléchargement statique (APK Android +
binaire du serveur dédié), servie à `https://<hôte>/factory/`.

## Déclenchement

Le workflow `.github/workflows/deploy.yml` ne tourne que sur un tag `v*` :

1. **Check** : tag = `v` + version de `Cargo.toml`, `cargo fmt --check`, `clippy -D warnings` et tests de `factory_shared` et
   `factory_server`.
2. **Build server** / **Build Android** : binaire Linux x86_64 et APK arm64
   (`versionName` = tag sans le `v`, `versionCode` = numéro de run).
3. **Publish release** : Release GitHub avec les deux fichiers.
4. **Deploy** : `deploy/deploy.sh` envoie la page sur l'hôte.

## Secrets du dépôt

| Nom | Rôle |
| --- | --- |
| `DEPLOY_HOST` | machine cible |
| `DEPLOY_USER` | utilisateur SSH ayant les droits root |
| `DEPLOY_SSH_KEY` | clé privée SSH autorisée sur la machine |

Variable optionnelle : `FACTORY_DEFAULT_SERVER`, adresse `ws://…` du serveur public
proposé dans l'application (compilée dans l'APK).

## Scripts (`deploy/`)

- `setup.sh` : prépare la machine (crée le dossier web). Idempotent, lancé à chaque
  déploiement.
- `install.sh` : remplace le contenu du dossier web en une seule bascule.
- `deploy.sh` : assemble la page (`deploy/site/`), l'APK et le serveur, les envoie
  par SSH, lance les deux scripts ci-dessus puis vérifie que la page répond.

Déploiement manuel, depuis une machine qui a l'APK et le binaire :

```sh
DEPLOY_HOST=exemple.org DEPLOY_USER=root ./deploy/deploy.sh v0.2.0
```

## À savoir

- L'hôte sert son `DocumentRoot` en statique : aucune configuration du serveur web
  n'est nécessaire, seulement le dossier `factory/`.
- Le client ne gère pas encore `wss://` (ewebsock compilé sans TLS) : un serveur
  public derrière HTTPS demandera d'activer TLS côté client.
- Identifiant Android : `com.jokogames.neonforge` (depuis la v0.1.1 ; la v0.1.0 utilisait
  un autre identifiant et doit être désinstallée à la main).
