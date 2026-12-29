# QuantFalcon

<p align="center">
  <a href="README.md">简体中文</a> ·
  <a href="README.zh-TW.md">繁體中文</a> ·
  <a href="README.en.md">English</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.ko.md">한국어</a> ·
  <a href="README.es.md">Español</a> ·
  <a href="README.fr.md">Français</a> ·
  <a href="README.de.md">Deutsch</a> ·
  <a href="README.pt.md">Português</a> ·
  <a href="README.ru.md">Русский</a>
</p>

<p align="center">
  <img src="src/assets/brand/quantfalcon.png" alt="QuantFalcon" width="128" />
</p>

Terminal de bureau multiplateforme pour les cotations et le trading. Une interface TSX et un cœur Rust s’exécutent sur des hôtes natifs NSH. Pile : NSH 0.10.1 + TSX + Rust nshm.

```sh
nsh check
nsh test
nsh run --target windows
nsh run --target macos
nsh run --target linux
```

## Fonctionnalités

- Fenêtre principale, menus, cotations en direct, chandeliers, timeshare, Tick, options et actualités.
- Données historiques locales, listes de suivi, dessins, indicateurs, formules et alertes de prix.
- Architecture de bureau multiplateforme : interface et cœur métier partagés, sans Electron ni WebView plein écran.
- La documentation est disponible en dix langues. L’interface de l’application prend actuellement en charge le chinois simplifié et l’anglais.
- Le trading réel reste désactivé. Les prix et les exécutions ne sont pas remplis avec des données simulées.

## Avantages multiplateformes

QuantFalcon est conçu comme une application de bureau multiplateforme. L’interface et les règles métier ne sont pas liées à la boîte à outils de fenêtrage d’un seul système d’exploitation.

1. **Un seul code source, plusieurs hôtes natifs.** NSH utilise un hôte Win32 sous Windows, un hôte AppKit sous macOS et un hôte GTK sous Linux. Le même `App.tsx`, les mêmes pages et le même cœur Rust peuvent être construits pour ces cibles de bureau.
2. **Bureau natif, et non une page web encapsulée.** Le projet n’utilise ni Electron, ni Tauri, ni WebView plein écran, ni runtime React DOM séparé. Fenêtres, menus, barres d’outils et tableaux s’exécutent sur l’hôte de bureau natif de chaque plateforme.
3. **Interface séparée du cœur métier.** TSX ne fait que composer l’interface. Les caches de cotations, listes de suivi, formules, indicateurs, données historiques et règles de fermeture en cas d’échec résident dans le cœur Rust ; ces règles n’ont donc pas à être réécrites lorsque l’hôte de bureau change.
4. **Les différences de plateforme restent localisées.** Windows utilise le magasin d’identifiants du système, l’empreinte machine et les API sonores. Les autres plateformes suivent le chemin de repli ou de fermeture en cas d’échec correspondant. Les capacités manquantes ne sont pas comblées par des cotations ou des exécutions simulées.
5. **Périmètre de vérification actuel.** Windows est la cible entièrement vérifiée, avec des notes d’installation. macOS et Linux sont construits à partir du même code source et des hôtes NSH. NSH fournit aussi des hôtes de développement Web, iOS et Android ; la documentation et les tests actuels de ce projet restent centrés sur le bureau.

---

## License

This project is licensed under GNU GPL v3.0 only.

SPDX identifier: `GPL-3.0-only`

Voir [LICENSE](LICENSE) pour le texte intégral de la licence.

Les composants tiers restent soumis à leurs licences d’origine. Voir [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Copyright

Copyright (C) 2026 Bevis

Le droit d’auteur reste détenu par les titulaires respectifs. Les contributeurs conservent le droit d’auteur de leurs contributions originales. Voir [COPYRIGHT](COPYRIGHT) et [docs/legal/COPYRIGHT.md](docs/legal/COPYRIGHT.md).

## Open Source Policy

Les éléments que le titulaire des droits est autorisé à licencier sont fournis sous GNU GPL-3.0-only. Toute personne peut utiliser, étudier, modifier et partager ces éléments conformément à cette licence.

Les éléments tiers, les ressources dont la provenance n’est pas confirmée et les composants qui nécessitent encore un examen manuel ne sont pas relicenciés en GPL du seul fait qu’ils figurent dans ce dépôt. Voir [docs/legal/LICENSING.md](docs/legal/LICENSING.md).

## Commercial Use

Commercial use is permitted.

Les particuliers comme les organisations peuvent utiliser ce projet. Des copies du logiciel GPL peuvent être vendues. Les services payants d’assistance, de déploiement, d’installation et de maintenance sont également autorisés. Voir [docs/legal/COMMERCIAL.md](docs/legal/COMMERCIAL.md).

## Modification Policy

La modification des éléments couverts par GPL-3.0-only est autorisée. Si une version modifiée est distribuée à des tiers, elle doit continuer de respecter GPL-3.0.

## Redistribution Policy

La redistribution du logiciel couvert, y compris les versions modifiées, est autorisée selon les conditions de GPL-3.0.

Modified versions distributed to others must comply with GPL-3.0 and provide the Corresponding Source as required by the license.

La distribution doit conserver les mentions de droit d’auteur, fournir la licence et transmettre les droits que GPL-3.0 accorde aux destinataires. Des restrictions supplémentaires contraires à GPL-3.0, telles que l’interdiction d’un usage commercial, d’une modification ou d’un fork, ne sont pas autorisées.

## Source Code Availability

Ce dépôt fournit le code source correspondant des éléments couverts par GPL-3.0-only. Les commandes de construction figurent ci-dessus. Les informations sur les dépendances et les tiers se trouvent dans [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

Si un installateur Windows est distribué, les obligations de Corresponding Source de GPL-3.0 s’appliquent toujours.

## Third-Party Components

Les bibliothèques, SDK, polices, icônes, sons et autres ressources tiers conservent leurs droits d’auteur et licences d’origine. Certaines ressources nécessitent encore un examen manuel de provenance et ne sont pas marquées comme validées. Voir [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Security Policy

Voir [SECURITY.md](SECURITY.md) pour signaler une vulnérabilité en privé. Ne divulguez pas de secrets actifs ni de détails de vulnérabilités non corrigées dans un ticket public.

## Disclaimer

Voir [DISCLAIMER.md](DISCLAIMER.md).
