# Architecture

```
crates/
  shared/   protocole, identités, RNG déterministe, génération du monde, règle de spawn
  server/   instance de monde autoritaire (lib + binaire factory-server)
  client/   jeu Bevy (lib cdylib pour Android, binaire pour desktop)
android/    projet Gradle minimal (NativeActivity, aucun code Java)
```

## Un seul chemin réseau

Le client parle **toujours** à un serveur via WebSocket (messages binaires
`postcard`). En solo, l'application lance le serveur dans un thread et s'y connecte
sur `127.0.0.1` ; en mode hôte LAN, ce même serveur écoute sur le réseau local et
répond à la découverte UDP. Le mode solo n'est donc pas un cas particulier : tout ce
qui marche en solo marche en réseau.

WebSocket a été choisi car il fonctionne à l'identique en natif, sur mobile et dans
un navigateur (export web prévu).

Le serveur est autoritaire sur le monde (monuments, spawns, persistance). Le
déplacement est pour l'instant calculé côté client et borné par le serveur
(vitesse max, limites du monde, correction en cas d'écart).

## Monde

- Une instance de monde = un serveur = un disque très grand (rayon 50 km).
- Le décor est généré de façon déterministe par chunks de 48 m à partir de la
  graine du monde (`shared::worldgen`) : identique sur tous les clients et
  serveurs, rien à transmettre. Il servira de base aux gisements de ressources.
- Le monument d'origine d'un joueur est généré à partir d'une graine dérivée de
  son identité et du monde : unique, et reconnaissable d'un monde à l'autre (même
  couleur).

## Pistes pour la fédération de mondes (pas encore implémentée)

Ce qui est déjà en place pour ne pas se fermer de portes :

- **Identité globale** : `PlayerId` est dérivé d'un secret local au joueur, pas
  attribué par un serveur. Le même joueur est reconnu partout. Prochaine étape :
  remplacer le secret par une paire de clés (ed25519) et signer le `Hello`, pour
  qu'un serveur n'ait jamais à connaître le secret d'un joueur venu d'ailleurs.
- **Mondes identifiés** : chaque instance a un `WorldId` aléatoire 64 bits, unique
  entre serveurs, et une graine propre.
- **Génération déterministe** : un serveur peut reconstruire le décor d'un monde
  voisin à partir de sa seule graine.

Idées pour la suite :

1. *Portails* : structures liant un point d'un monde A à un point d'un monde B
   (adresse du serveur + `WorldId` + position). Traverser = se reconnecter au
   serveur B avec un jeton de transfert signé par A (inventaire, provenance).
2. *Frontières partagées* : deux mondes accolés le long d'une couture ; les
   serveurs échangent l'état proche de la frontière (passerelle serveur↔serveur
   sur le même protocole WebSocket).
3. *Annuaire* : un petit service listant les mondes publics, leurs adresses et
   leurs liens.
4. *Échanges inter-mondes* : convoyeurs/logistique traversant les portails
   (le cœur de l'auto-usinage en réseau).

## Contraintes Android (NativeActivity)

- Tant que la boucle d'événements de Bevy ne tourne pas, le thread UI Java attend
  le thread natif à chaque rappel de cycle de vie (`onStart`, `onResume`, fenêtre).
  Rien de lent ne doit donc s'exécuter avant `App::run` : au-delà de ~5 s, Android
  tue l'app (ANR). Le rapport de plantage (lecture de logcat) est construit dans un
  thread et partagé uniquement depuis le bouton du menu.
- Téléphones d'entrée de gamme : pools de threads Bevy plafonnés (4 au total) et
  serveur embarqué sur un runtime tokio mono-thread.
- Le rapport filtre logcat sur les lignes ANR et `lmkd`/`lowmemorykiller` pour
  distinguer un arrêt système (ANR, mémoire) d'un plantage du pilote graphique.
