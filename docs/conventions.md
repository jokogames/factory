# Conventions

- Code, commentaires et messages de journal en anglais ; textes affichés au joueur
  en français.
- `cargo fmt` (voir `rustfmt.toml`) et `cargo clippy --workspace --all-targets -- -D warnings`
  sans avertissement.
- Pas de `unwrap()` / `expect()` hors tests : erreurs propagées, ou dégradation
  explicite et journalisée. Les `Mutex` se verrouillent avec
  `factory_shared::sync::lock`, qui survit à un verrou empoisonné.
- `unsafe` limité à deux points Android, chacun commenté (`// SAFETY:`) :
  redirection de stderr (`crash.rs`) et appel JNI du menu de partage (`report.rs`).
- Toute nouvelle logique s'accompagne de tests unitaires.
- Une seule branche, `main` ; la CI ne se déclenche que sur un tag `v*`.
