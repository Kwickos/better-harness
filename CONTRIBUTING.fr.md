[English](CONTRIBUTING.md) · Français

# Contribuer

Tout le monde est bienvenu : tes commits restent à toi, et ton nom reste sur le changement dans `main`.

1. Forke le dépôt et clone ton fork. [Développement](docs/DEVELOPMENT.fr.md) explique comment lancer l'app et ses tests.
2. Fais un seul changement par PR, signé avec ta propre identité git. Dans ton fork, nomme la branche comme tu veux.
3. Ouvre une PR vers `main`, titrée `<type>: <description>` : `fix: keep the scroll position`. Dis ce qui change, pourquoi, et comment tu l'as testé.

Pour ta première PR, la CI attend qu'un mainteneur la lance. Un mainteneur peut ajouter des commits à ta branche avant le merge : laisse « Allow edits by maintainers » coché.

Une idée de gros changement ? Ouvre d'abord une issue, pour se mettre d'accord avant d'écrire le code.

# Règles du dépôt

`main` ne bouge que par une PR mergée en squash. Tout le reste en découle, et rien ne passe à côté : GitHub refuse ce que les hooks laisseraient filer.

## Branches

| Branche | Ce que c'est | Qui la fait avancer |
| --- | --- | --- |
| `main` | Le développement : tout changement arrive ici. | Les PR mergées en squash. |
| `beta` | La dernière release publiée, bêta ou stable : ce que les testeurs utilisent. | `npm run release`, à chaque release. |
| `stable` | La dernière release stable : ce que toutes les apps installées utilisent. | `npm run release`, pour les versions stables. |
| `<type>/<sujet>` | Un changement en cours, supprimé une fois mergé. | Toi, puis la PR. |

`beta` et `stable` n'avancent que vers l'avant, toujours sur un commit de `main` tagué par une release, et ne sont jamais supprimées. Personne n'y pousse à la main.

## Travailler

1. **Une branche par ajout**, nommée `<type>/<sujet>` : `feat/canal-beta`, `fix/scroll-liste`. Le sujet s'écrit en minuscules, chiffres et tirets. Seules les branches de ce dépôt sont contrôlées, pas celles d'un fork.
   - Types : `feat`, `fix`, `perf`, `refactor`, `docs`, `test`, `build`, `ci`, `chore`, `revert`.
   - `features/…` est le préfixe des sessions de l'app Claude : il est accepté tel quel.
   - `release/v…` est réservé à `npm run release`.
2. **Chacun signe ses commits**, et peut créditer des co-auteurs. Seuls ceux de Kwickos sont contrôlés : ils utilisent l'adresse noreply du compte, `126871467+Kwickos@users.noreply.github.com`, sinon GitHub créditerait quelqu'un d'autre.
3. **Une PR vers `main`** dont le titre suit `<type>: <description>` (ou `<type>(zone): …`), 72 caractères au maximum, sans point final. Ce titre devient le commit de `main`.
4. **La CI doit passer** : `rules` (branche, titre, version, et une release faite par Kwickos seulement), `web` (`npm run build`) et `rust` (`cargo check` de `src-tauri` et `native`).
5. **Merge en squash.** La branche est supprimée sur GitHub après le merge.

La version ne change jamais dans une PR ordinaire : seul `npm run release` la monte.

## Issues

Une issue part d'un des trois modèles : **Bug**, **Enhancement** (nouvelle fonction ou amélioration) ou **Documentation**. Chaque modèle pose son label (`bug`, `enhancement`, `documentation`). Les issues vierges sont désactivées. Une PR qui règle une issue l'indique dans sa description (`Closes #12`).

## Publier

Depuis `main` à jour, sur ce Mac :

```bash
npm run release -- 0.2.0 "Ce qui change"
```

```bash
npm run release -- 0.3.0-beta.1 "Ce qui change"
```

```bash
npm run release -- 0.2.0 --dry-run
```

Le script vérifie le compte Kwickos, les hooks et les protections GitHub. Il construit l'app sur une branche `release/v<version>`, puis ouvre la PR `release: v<version>`. Il attend la CI, merge en squash, tague ce commit de `main`, publie la release et y fait avancer `beta` (et `stable` pour une version stable). Si une étape échoue, la PR est fermée et rien n'est publié. Une fois la PR mergée, relancer la même commande reprend à la publication, et remplace le brouillon qu'un envoi interrompu laisse sur GitHub.

- **Stable** `x.y.z` : la release devient « latest », et les apps installées se mettent à jour.
- **Bêta** `x.y.z-beta.N` : la release est une pré-release, proposée seulement aux apps sur le canal bêta (Réglages → À propos). Les apps stables ne la voient jamais.

Les tags `v…` et les releases publiées ne se modifient ni ne se suppriment. Une erreur se corrige par une nouvelle version.

## Où c'est appliqué

| Couche | Ce qu'elle fait | Contournable ? |
| --- | --- | --- |
| GitHub (`scripts/protections.mjs`) | `main` : PR obligatoire, squash seul, CI `rules` `web` `rust`, historique linéaire, pas de force-push ni de suppression. Branches : seuls les noms autorisés se créent. `beta`, `stable` : vers l'avant seulement, jamais supprimées. Tags : seuls les `v…` se créent, aucun ne bouge ni ne disparaît. Releases immuables. | Non : aucune exception, même pour le propriétaire. |
| CI (`.github/workflows/`) | Contrôles d'une PR, exigés par GitHub avant le merge. | Non. |
| Hooks git (`.githooks/`) | Refusent localement : commit sur `main`, commit signé Kwickos avec une autre adresse ou avec un `Co-authored-by`. Lors d'un push vers ce dépôt, pas vers un fork : push vers `main`, mauvais nom de branche, tag hors release, `beta` ou `stable` déplacée ailleurs que vers l'avant sur un commit de release. | Avec `--no-verify`, mais GitHub refuse ensuite. |
| Sessions Claude (`.claude/settings.json`) | Bloquent `--no-verify`, le débranchement des hooks (y compris via `sh -c`, `xargs`, alias), les push de `main`, `beta`, `stable` ou de tags, les merges hors squash, `--admin`, les releases à la main et les écritures de l'API dans les protections. Une PR qui touche aux règles se merge par l'utilisateur sur github.com, jamais par une session. | Non, pour une session Claude. |

Les hooks s'activent avec `npm install`, et à chaque démarrage d'une session Claude. À la main : `node scripts/rules.mjs install`.

## Changer une règle

Les règles vivent dans `scripts/rules.mjs`, les protections GitHub dans `scripts/protections.mjs`. On les change par une PR, comme le reste. Une fois la PR mergée :

```bash
npm run protections
```

Le script n'applique que la version mergée sur `main`. `npm run protections:verify` compare GitHub au fichier, et la release refuse de partir s'ils diffèrent.
