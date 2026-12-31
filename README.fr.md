<div align="center">

<img src="docs/readme/icon.png" width="128" alt="">

# Better Harness

**Claude Code, dans une vraie app Mac.**

Tes conversations, un terminal, un navigateur et tes changements dans une seule fenêtre.<br>Écrite en Rust, dessinée sur le GPU, pilotée par le CLI <code>claude</code> officiel.

[![Release](https://img.shields.io/github/v/release/Kwickos/better-harness?include_prereleases&label=version&color=5ba33c)](https://github.com/Kwickos/better-harness/releases) ![macOS 13+](https://img.shields.io/badge/macOS-13%2B-1b2f62) ![Rust](https://img.shields.io/badge/natif-Rust-3fb4dc)

**[Télécharger](https://github.com/Kwickos/better-harness/releases)** · [Fonctionnalités](#fonctionnalités) · [Raccourcis](#raccourcis) · [Développement](docs/DEVELOPMENT.fr.md) · [English](README.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/hero-dark.webp">
  <img src="docs/readme/hero-light.webp" alt="La fenêtre de Better Harness : les conversations à gauche, une tâche terminée au milieu, un terminal à droite">
</picture>

</div>

## Le même Claude, une meilleure fenêtre

Better Harness ne remplace pas Claude Code : il le fait tourner. C'est le **CLI `claude` officiel**, celui que tu as déjà, qui travaille. Tu gardes donc ton abonnement, tes skills, tes hooks, tes plugins et tes serveurs MCP. Ce qui change, c'est tout ce qu'il y a autour.

- **Natif.** Pas d'Electron, pas de page web pour l'interface. Du Rust et [GPUI](https://www.gpui.rs), avec un vrai effet de verre macOS que tu règles.
- **Sobre.** Aucun processus avant ton premier message, trois en vie au maximum, et ceux qui ne font rien s'endorment. Ils reprennent là où ils en étaient.
- **À toi.** Ton historique est lu dans `~/.claude/projects`, là où le CLI le range. Une conversation commencée dans le terminal apparaît ici.

## Fonctionnalités

<table>
<tr>
<td width="50%"><img src="docs/readme/permission.webp" alt="Une demande d'autorisation qui montre le changement d'un fichier"></td>
<td width="50%"><img src="docs/readme/next-step.webp" alt="Une tâche terminée : un court résumé et deux boutons"></td>
</tr>
<tr>
<td valign="top"><b>Tu vois avant de dire oui</b><br>Chaque demande montre le changement exact. Autorise, autorise toujours ou refuse, au clavier.</td>
<td valign="top"><b>La réponse, pas le bruit</b><br>Quand Claude a fini, ses étapes se replient. Il reste la réponse, et des boutons pour la suite.</td>
</tr>
<tr>
<td width="50%"><img src="docs/readme/changes.webp" alt="La liste des fichiers changés et le diff de l'un d'eux"></td>
<td width="50%"><img src="docs/readme/characters.webp" alt="Un renard low poly tape sur son ordinateur, derrière le champ de message d'une conversation"></td>
</tr>
<tr>
<td valign="top"><b>Tous les changements au même endroit</b><br>Les fichiers que Git voit changés, avec leur diff. Remets-en un comme avant en un clic : ta version va à la Corbeille.</td>
<td valign="top"><b>Quelqu'un avec qui travailler</b><br>Un personnage se tient derrière le champ de message : il tape au clavier pendant que Claude travaille, fait signe quand c'est fini et se baisse pour te laisser lire. Un renard pour Opus, un chat pour Sonnet, un lapin pour Haiku.</td>
</tr>
</table>

### Tout à côté de la conversation

- **Terminal.** Ton propre shell dans le dossier du projet, avec des onglets. Les commandes continuent quand il est fermé, et leur sortie part à Claude en un clic.
- **Navigateur.** Des onglets, à côté du code. Claude peut ouvrir une page, cliquer, écrire et lire la console, sous tes yeux.
- **Serveurs.** Les serveurs de dev de `package.json` ou de `.claude/launch.json`, avec leurs journaux. C'est toi qui les lances, ou Claude.
- **Simulateur iOS.** L'écran d'un simulateur en direct. Touche-le toi-même, ou laisse Claude essayer ton app.
- **Fichiers.** Parcours, prévisualise et modifie le projet sans quitter la fenêtre.

### Et dans les détails

- **Worktrees.** Donne à une conversation sa propre copie du projet, sur sa propre branche.
- **Des chats sans projet**, pour tout ce qui n'est pas du code.
- **Écris pendant que Claude travaille.** Ton message attend son tour.
- **Laisse-le finir.** Le Mac reste éveillé jusqu'à ce que Claude ait terminé, agents en arrière-plan compris, ou qu'il ait besoin de toi.
- **Demande en aparté.** `⌘;` ou `/btw` : Claude répond sans s'arrêter, et la conversation n'en garde rien.
- **`@` et `/`** pour citer un fichier ou appeler un skill. Glisse des fichiers, colle une capture.
- **Ta consommation d'un coup d'œil.** Un cercle pour le contexte et tes limites.
- **Seulement les serveurs MCP utiles**, pour démarrer plus vite.
- **Clair, sombre, français, anglais.**

## Installer

1. Télécharge le `.dmg` dans les [releases](https://github.com/Kwickos/better-harness/releases) et glisse l'app dans Applications.
2. L'app n'est pas encore notariée par Apple, donc macOS la bloque. Débloque-la une fois :

   ```bash
   xattr -dr com.apple.quarantine "/Applications/Better Harness.app"
   ```

3. Ouvre-la. Le [CLI `claude`](https://code.claude.com/docs) doit être installé et connecté.

Elle tourne à partir de **macOS 13 Ventura**, sur Apple Silicon et Intel. Ensuite elle se met à jour toute seule, et la signature de chaque mise à jour est vérifiée.

> [!NOTE]
> L'app montrée ici est la **0.4, en bêta**. La dernière version stable, la 0.3, est la précédente, avec une interface web. Pour passer de la 0.3 à la 0.4, active les bêtas dans ses réglages.

## Raccourcis

| Action | Touches | Panneau | Touches |
|---|---|---|---|
| Rechercher | `⌘K` | Terminal | `⇧⌘T` |
| Nouvelle conversation | `⌘N` | Navigateur et serveurs | `⇧⌘B` |
| Sans projet | `⇧⌘N` | Fichiers | `⇧⌘F` |
| Arrêter Claude | `⌘.` | Changements | `⌘D` |
| Autoriser | `⌘↵` | Simulateur iOS | `⇧⌘S` |
| Refuser | `⌘⌫` | Agents au travail | `⇧⌘A` |

La liste complète est dans **Réglages → Raccourcis**.

## Pour aller plus loin

- [Développement](docs/DEVELOPMENT.fr.md) : lancer depuis les sources, diagnostic, releases.
- [Contribuer](CONTRIBUTING.fr.md) : branches, PR et règles.
- [Pourquoi cette app existe](docs/ANALYSIS.md) (en anglais) : où passent le CPU et la mémoire de Claude Desktop. Les [mesures](docs/MEASUREMENTS.md) de Better Harness datent de sa version web, la 0.1.

## Merci

[GPUI](https://www.gpui.rs) dessine la fenêtre et [Alacritty](https://github.com/alacritty/alacritty) fait tourner le terminal. Les icônes viennent de [Solar](https://www.figma.com/community/file/1166831539721848736) par 480 Design, sous licence [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).

Better Harness est un projet indépendant, sans lien avec Anthropic. Claude est une marque d'Anthropic.
