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

Кроссплатформенный настольный терминал котировок и торговли. Интерфейс написан на TSX, бизнес-ядро — на Rust, всё приложение работает на нативном настольном фреймворке NSH.

```sh
nsh check
nsh test
nsh run --target windows
nsh run --target macos
nsh run --target linux
```

## Фреймворк

Этот проект использует **NSH 0.10.1**. Он не использует Electron, Tauri и не является оболочкой браузера.

| Слой | Технология | Назначение |
| --- | --- | --- |
| Настольный фреймворк | NSH 0.10.1 | Нативные окна, меню, трей, стыковка, таблицы и упаковка |
| Интерфейс | TSX | Функциональные компоненты в движке QuickJS |
| Бизнес-ядро | Rust nshm `quantfalcon-native` | Котировки, формулы, SQLite, сеть и правила отказа при ошибке |
| Среда выполнения | QuickJS | Без DOM, без Node и без отдельного React DOM |

- Нет фронтенд-проекта `package.json` / npm.
- Интерфейс вызывает API фреймворка через `nsh`, `nsh/base` и `nsh/desktop`.
- Нативные возможности входят в ядро Rust через `import { Core } from "quantfalcon-native"`.
- Хост Windows — Win32, хост macOS — AppKit, хост Linux — GTK.

## Возможности

- Главное окно, меню, котировки в реальном времени, свечи, таймшер, Tick, опционы и новости.
- Локальные исторические данные, списки наблюдения, рисование, индикаторы, формулы и ценовые оповещения.
- Кроссплатформенная настольная архитектура: общий интерфейс и бизнес-ядро без Electron и полнооконного WebView.
- Документация и интерфейс приложения доступны на десяти языках: упрощённый китайский, традиционный китайский, English, 日本語, 한국어, Français, Deutsch, Español, Português и Русский.
- Системный трей на macOS, Windows и Linux: закрытие главного окна оставляет QuantFalcon в трее; значок трея, значок Dock/панели задач или повторный запуск восстанавливают окно.
- Реальная торговля остаётся отключённой. Цены и сделки не заполняются имитационными данными.

## Кроссплатформенные преимущества

QuantFalcon спроектирован как кроссплатформенное настольное приложение. Интерфейс и бизнес-правила не привязаны к оконному инструментарию одной операционной системы.

1. **Один исходный код, несколько нативных хостов.** NSH использует хост Win32 в Windows, хост AppKit в macOS и хост GTK в Linux. Один и тот же `App.tsx`, те же страницы и то же ядро Rust можно собирать для этих настольных целей.
2. **Нативный рабочий стол, а не обёрнутая веб-страница.** Проект не использует Electron, Tauri, полнооконный WebView или отдельную среду React DOM. Окна, меню, панели инструментов и таблицы работают на нативном настольном хосте каждой платформы.
3. **Интерфейс отделён от бизнес-ядра.** TSX только собирает интерфейс. Кэш котировок, списки наблюдения, формулы, индикаторы, исторические данные и правила отказа при ошибке находятся в ядре Rust, поэтому эти правила не нужно переписывать при смене настольного хоста.
4. **Платформенные различия локализованы.** Windows использует системное хранилище учётных данных, отпечаток машины и звуковые API. Другие платформы используют соответствующий резервный путь или путь отказа при ошибке. Недостающие возможности не заполняются имитационными котировками или имитационными сделками.
5. **Текущий объём проверки.** Windows — полностью проверенная цель с инструкциями по установке. macOS и Linux собираются из того же исходного кода и тех же хостов NSH. NSH также предоставляет среды разработки для Web, iOS и Android; текущая документация и тесты этого проекта по-прежнему ориентированы на настольные системы.

## Build and Packaging

Упаковка выполняется через `make`; полный список целей показывает `make help`.

```sh
make doctor          # check nsh, Rust, Zig, cargo-zigbuild, Python
make check           # nsh check
make test            # nsh test
make package         # package for the current host
make dist            # all packages this host can build, into dist/
```

| Target | Output |
| --- | --- |
| `make package-macos` | `dist/QuantFalcon.app` and `dist/QuantFalcon-<version>-macos-<arch>.zip` (macOS host, ad-hoc signed) |
| `make package-macos-dmg` | `dist/QuantFalcon-<version>-macos-<arch>.dmg` |
| `make package-windows` | `dist/QuantFalcon-<version>-windows-x86_64.zip` and `.exe` (Zig cross build) |
| `make package-linux` | `dist/QuantFalcon-<version>-linux-x86_64.tar.gz` (native on Linux, Zig cross build elsewhere) |
| `make package-linux-deb` | the same runner as `.deb` besides the `.tar.gz` |

Как устроена кроссплатформенная упаковка:

- `nsh package` produces the per-platform app directory and archives from
  `nsh.json` (name, id, version, icon `src/assets/brand/quantfalcon.png`).
- `scripts/zig-cargo` is a `CARGO` wrapper for `nsh package`: it redirects
  nsh's release-runner builds for other targets through `cargo-zigbuild`
  and places the binaries where nsh expects them.
- **Windows** is cross-built with `cargo-zigbuild --target
  x86_64-pc-windows-gnu` (`make package-windows`). The app icon (generated
  from `quantfalcon.png`), version info and application manifest are
  compiled by `zig rc` from `packaging/windows/quantfalcon.rc` and linked
  into `QuantFalcon.exe` (`make windows-res`).
- **Linux** is cross-built with `cargo-zigbuild --target
  x86_64-unknown-linux-gnu.2.39` against an Ubuntu GTK 4 sysroot fetched by
  `make linux-sysroot` into `.nsh/linux-sysroot` (see
  `scripts/linux-sysroot.py`). On a Linux host, `make package-linux` builds
  natively instead.
- **macOS** is built on a macOS host by nsh itself.

Требования: `nsh` 0.10.1, набор инструментов Rust, `cargo-zigbuild`, `zig` и `python3`; для `make icons` дополнительно нужен Pillow. `make doctor` сообщает, каких компонентов не хватает.

---

## License

This project is licensed under GNU GPL v3.0 only.

SPDX identifier: `GPL-3.0-only`

Полный текст лицензии см. в [LICENSE](LICENSE).

Сторонние компоненты остаются под своими исходными лицензиями. См. [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Copyright

Copyright (C) 2026 Bevis

Авторские права сохраняются за соответствующими правообладателями. Участники сохраняют авторские права на свои оригинальные вклады. См. [COPYRIGHT](COPYRIGHT) и [docs/legal/COPYRIGHT.md](docs/legal/COPYRIGHT.md).

## Open Source Policy

Материалы, которые правообладатель вправе лицензировать, предоставляются на условиях GNU GPL-3.0-only. Любой может использовать, изучать, изменять и распространять эти материалы при соблюдении данной лицензии.

Сторонние материалы, ресурсы с неподтверждённым происхождением и компоненты, требующие ручной проверки, не перелицензируются как GPL только потому, что они находятся в этом репозитории. См. [docs/legal/LICENSING.md](docs/legal/LICENSING.md).

## Commercial Use

Commercial use is permitted.

Частные лица и организации могут использовать этот проект. Копии GPL-программы можно продавать. Также допускаются платные услуги поддержки, развёртывания, установки и сопровождения. См. [docs/legal/COMMERCIAL.md](docs/legal/COMMERCIAL.md).

## Modification Policy

Изменение материалов, покрытых GPL-3.0-only, разрешено. Если изменённая версия распространяется среди других лиц, она должна по-прежнему соответствовать GPL-3.0.

## Redistribution Policy

Распространение покрытого программного обеспечения, включая изменённые версии, разрешено на условиях GPL-3.0.

Modified versions distributed to others must comply with GPL-3.0 and provide the Corresponding Source as required by the license.

При распространении необходимо сохранять уведомления об авторских правах, предоставлять лицензию и передавать права, которые GPL-3.0 даёт получателям. Дополнительные ограничения, противоречащие GPL-3.0, например запрет коммерческого использования, изменений или форков, не допускаются.

## Source Code Availability

Этот репозиторий предоставляет соответствующий исходный код материалов, покрытых GPL-3.0-only. Команды сборки указаны выше. Сведения о зависимостях и сторонних компонентах приведены в [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

При распространении установщика Windows также необходимо соблюдать требования GPL-3.0 о Corresponding Source.

## Third-Party Components

Сторонние библиотеки, SDK, шрифты, значки, звуки и другие ресурсы сохраняют свои исходные авторские права и лицензии. Для части ресурсов происхождение ещё не подтверждено, и они не считаются прошедшими проверку. См. [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Security Policy

Сообщайте об уязвимостях конфиденциально согласно [SECURITY.md](SECURITY.md). Не публикуйте действующие секреты или подробности неисправленных уязвимостей в открытом issue.

## Disclaimer

См. [DISCLAIMER.md](DISCLAIMER.md).
