[English](DEVELOPMENT.md) · Français

# Développement

Comment lancer Better Harness depuis ses sources, chercher un problème et publier une version. Les règles des branches et des PR sont dans [CONTRIBUTING.fr.md](../CONTRIBUTING.fr.md).

## Lancer

Prérequis : un Rust stable récent (édition 2024), Node ≥ 20, les outils en ligne de commande de Xcode, et le CLI `claude` installé et connecté.

```bash
npm install
npm run app
```

`npm run bundle` produit `Better Harness.app`, universelle, dans `native/target/bundle/`.

Les tests, depuis `native/` :

```bash
cargo test --features driver
```

## Essayer sans toucher à tes réglages ni à ton quota

- **Démo.** `BH_DEMO=1` joue une conversation écrite d'avance, sans lancer le CLI.
- **Autres réglages.** `BH_DATA=<dossier>` garde les réglages d'un essai dans ce dossier.
- **Faux CLI.** `scripts/fake-claude.py` parle le même protocole : streaming, appel d'outil, demande de permission et résultat. Mets son chemin dans `claudePath`, dans le `settings.json` de ton dossier `BH_DATA`.

## Où sont les choses

```
native/src/
  main.rs       fenêtre, menu, boucle d'événements
  app.rs        état de la fenêtre, touches, actions
  view.rs       barre latérale, conversation, champ de saisie
  side.rs       les panneaux à côté de la conversation
  term.rs       terminal : dessin, touches, souris, onglets
  panes.rs      navigateur et serveurs
  agents.rs     agents au travail
  pal.rs        le personnage au-dessus du champ de saisie
  engine/       ne sait rien de l'interface, lui envoie des événements
    hub.rs        sessions, processus claude, permissions, mise en veille
    protocol.rs   les messages stream-json du CLI en événements
    history.rs    lecture partielle de ~/.claude/projects
    terminal.rs   shell et écran (alacritty_terminal)
    worktree.rs   copies à part d'un projet
    updates.rs    mises à jour de l'app, signature comprise
native/assets/  icônes et personnages
art/characters/  les scripts Blender qui fabriquent les personnages
src-tauri/helper/  le pont vers le simulateur iOS
```

`src/` et `src-tauri/` sont la version web, publiée jusqu'à la 0.3. L'app native prend sa place en se mettant à jour.

## Diagnostic

- **Journal du protocole.** Lance l'app avec la variable `BH_PROTOCOL_LOG`. Chaque ligne échangée avec le CLI y est écrite, horodatée (`→` envoyé, `←` reçu).

  ```bash
  open --env BH_PROTOCOL_LOG=/tmp/bh-protocol.log "native/target/bundle/Better Harness.app"
  ```

- **CLI muet.** Si le CLI ne répond pas dans les 20 s après son lancement, une notice s'affiche avec la fin de son stderr.
- **Demandes d'accès macOS.** macOS demande l'autorisation la première fois que l'app accède à un dossier protégé (Documents, Bureau…). Avec une signature ad hoc, la demande revient **après chaque rebuild**. Tant que la demande n'a pas reçu de réponse, le CLI attend. Seul un certificat stable l'évite, et la release n'en a pas encore.

## Mises à jour

L'app cherche une nouvelle version 20 s après son lancement, puis toutes les 6 heures. Elle lit `latest.json` dans la dernière release de ce dépôt. Une version trouvée se télécharge en arrière-plan et sa signature est vérifiée. Ensuite, **Redémarrer pour mettre à jour** apparaît en bas de la barre latérale. Si tu ne cliques pas, elle s'installe à la fermeture de l'app. **Réglages → Conversations → Better Harness** permet aussi de lancer la recherche à la main.

Au même endroit, **Essayer les bêtas** choisit ce que tu reçois. Désactivé (par défaut), l'app lit la dernière release. Activé, elle prend la release la plus récente, bêta ou stable, via l'API GitHub. Revenir en stable garde la bêta installée jusqu'à une version stable plus haute : une mise à jour ne revient jamais en arrière.

Le CLI `claude` est lui aussi tenu à jour : 40 s après le lancement, puis toutes les 6 heures, l'app lance `claude update`, qui le met à jour selon sa méthode d'installation et son canal de mises à jour. Les conversations en cours gardent leur version jusqu'à leur prochain démarrage. **Réglages → Conversations → Claude Code** le désactive, ou le lance à la main.

## Publier une version

Les versions sont publiées depuis ce Mac, sous le compte GitHub **Kwickos** uniquement, à partir de `main` à jour :

```bash
npm run release -- 0.2.0 "Ce qui change"
```

Une bêta s'écrit `0.3.0-beta.1` : elle est publiée en pré-release, proposée seulement aux apps sur le canal bêta.

Le script s'arrête si gh, git ou le remote ne sont pas Kwickos, si des modifications ne sont pas commitées, ou si les protections GitHub ont changé. Il fait ensuite, dans l'ordre :

1. il monte la version dans `package.json`, les deux `Cargo.toml` et `tauri.conf.json`, sur une branche `release/v<version>` ;
2. il construit l'app native universelle (`native/`, par `scripts/bundle.mjs`) ;
3. il vérifie que chaque binaire démarre sur macOS 13 ;
4. il signe le paquet de mise à jour avec `~/.tauri/better-harness.key` (mot de passe dans le Trousseau, élément « better-harness updater key ») ;
5. il ouvre la PR `release: v<version>`, attend la CI, puis la merge en squash ;
6. il tague ce commit de `main`, puis crée la release avec le `.dmg`, le `.app.tar.gz` et `latest.json` ;
7. il y fait avancer la branche `beta`, et `stable` aussi pour une version stable.

**Sauvegarde la clé et son mot de passe.** Sans eux, les apps déjà installées ne pourront plus se mettre à jour.

`npm run bundle -- --package` produit les mêmes fichiers dans `release/` sans toucher à git ni à GitHub.

Branches, PR, CI et protections GitHub : voir [CONTRIBUTING.fr.md](../CONTRIBUTING.fr.md).
