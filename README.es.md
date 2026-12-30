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

Terminal de escritorio multiplataforma para cotizaciones y negociación. La interfaz es TSX, el núcleo de negocio es Rust y toda la aplicación se ejecuta sobre el framework de escritorio nativo NSH.

```sh
nsh check
nsh test
nsh run --target windows
nsh run --target macos
nsh run --target linux
```

## Framework

Este proyecto usa **NSH 0.10.1**. No usa Electron, Tauri ni un envoltorio de navegador.

| Capa | Tecnología | Función |
| --- | --- | --- |
| Framework de escritorio | NSH 0.10.1 | Ventanas nativas, menús, bandeja, acoplamiento, tablas y empaquetado |
| Interfaz | TSX | Componentes de función que se ejecutan en el motor QuickJS |
| Núcleo de negocio | Rust nshm `quantfalcon-native` | Cotizaciones, fórmulas, SQLite, red y reglas de cierre ante fallo |
| Runtime | QuickJS | Sin DOM, sin Node y sin React DOM independiente |

- No hay un proyecto frontend `package.json` / npm.
- La interfaz llama a las APIs del framework mediante `nsh`, `nsh/base` y `nsh/desktop`.
- Las capacidades nativas entran al núcleo Rust mediante `import { Core } from "quantfalcon-native"`.
- El host de Windows es Win32, el de macOS es AppKit y el de Linux es GTK.

## Funciones

- Ventana principal, menús, cotizaciones en vivo, velas, tiempo compartido, Tick, opciones y noticias.
- Datos históricos locales, listas de seguimiento, dibujos, indicadores, fórmulas y alertas de precio.
- Arquitectura de escritorio multiplataforma: interfaz y núcleo de negocio compartidos, sin Electron ni un WebView de ventana completa.
- La documentación y la interfaz de la aplicación están disponibles en diez idiomas: chino simplificado, chino tradicional, English, 日本語, 한국어, Français, Deutsch, Español, Português y Русский.
- Bandeja del sistema en macOS, Windows y Linux: al cerrar la ventana principal, QuantFalcon sigue en la bandeja; el icono de la bandeja, el del Dock/barra de tareas o un segundo inicio restauran la ventana.
- La negociación real permanece desactivada. Los precios y las ejecuciones no se rellenan con datos simulados.

## Ventajas multiplataforma

QuantFalcon está diseñado como una aplicación de escritorio multiplataforma. La interfaz y las reglas de negocio no quedan atadas al kit de ventanas de un solo sistema operativo.

1. **Un solo código fuente, varios hosts nativos.** NSH usa un host Win32 en Windows, un host AppKit en macOS y un host GTK en Linux. El mismo `App.tsx`, las mismas páginas y el mismo núcleo Rust pueden compilarse para estos destinos de escritorio.
2. **Escritorio nativo, no una página web envuelta.** El proyecto no usa Electron, Tauri, un WebView de ventana completa ni un runtime React DOM independiente. Ventanas, menús, barras de herramientas y tablas se ejecutan en el host de escritorio nativo de cada plataforma.
3. **Interfaz separada del núcleo de negocio.** TSX solo compone la interfaz. Las cachés de cotizaciones, las listas de seguimiento, las fórmulas, los indicadores, los datos históricos y las reglas de cierre ante fallo viven en el núcleo Rust, de modo que esas reglas no hay que reescribirlas al cambiar de host de escritorio.
4. **Las diferencias de plataforma se mantienen localizadas.** Windows usa el almacén de credenciales del sistema, la huella de máquina y las API de sonido. Otras plataformas usan la ruta de reserva o de cierre ante fallo correspondiente. Las capacidades ausentes no se rellenan con cotizaciones simuladas ni ejecuciones simuladas.
5. **Alcance actual de verificación.** Windows es el destino verificado por completo, con notas de instalación. macOS y Linux se construyen a partir del mismo código fuente y de los hosts NSH. NSH también ofrece hosts de desarrollo Web, iOS y Android; la documentación y las pruebas actuales de este proyecto siguen centradas en el escritorio.

## Build and Packaging

El empaquetado se hace con `make`; ejecute `make help` para ver la lista completa de destinos.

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

Así funciona el empaquetado multiplataforma:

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

Requisitos: `nsh` 0.10.1, una cadena de herramientas Rust, `cargo-zigbuild`, `zig` y `python3`; `make icons` necesita además Pillow. `make doctor` indica qué piezas faltan.

---

## License

This project is licensed under GNU GPL v3.0 only.

SPDX identifier: `GPL-3.0-only`

Consulte [LICENSE](LICENSE) para el texto completo de la licencia.

Los componentes de terceros siguen sujetos a sus licencias originales. Consulte [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Copyright

Copyright (C) 2026 Bevis

Los derechos de autor permanecen en manos de sus respectivos titulares. Los colaboradores conservan los derechos de autor de sus contribuciones originales. Consulte [COPYRIGHT](COPYRIGHT) y [docs/legal/COPYRIGHT.md](docs/legal/COPYRIGHT.md).

## Open Source Policy

Los materiales que el titular de los derechos puede licenciar se ofrecen bajo GNU GPL-3.0-only. Cualquiera puede usar, estudiar, modificar y compartir esos materiales conforme a esa licencia.

Los materiales de terceros, los recursos de procedencia no confirmada y los componentes que aún requieren revisión manual no se relicencian como GPL solo por aparecer en este repositorio. Consulte [docs/legal/LICENSING.md](docs/legal/LICENSING.md).

## Commercial Use

Commercial use is permitted.

Tanto particulares como organizaciones pueden usar este proyecto. Se pueden vender copias del software GPL. También se permiten servicios de pago de soporte, despliegue, instalación y mantenimiento. Consulte [docs/legal/COMMERCIAL.md](docs/legal/COMMERCIAL.md).

## Modification Policy

Se permite modificar los materiales cubiertos por GPL-3.0-only. Si una versión modificada se distribuye a terceros, debe seguir cumpliendo GPL-3.0.

## Redistribution Policy

La redistribución del software cubierto, incluidas las versiones modificadas, está permitida bajo las condiciones de GPL-3.0.

Modified versions distributed to others must comply with GPL-3.0 and provide the Corresponding Source as required by the license.

La distribución debe conservar los avisos de derechos de autor, incluir la licencia y transmitir los derechos que GPL-3.0 concede a los destinatarios. No se permiten restricciones adicionales que entren en conflicto con GPL-3.0, como prohibir el uso comercial, la modificación o los forks.

## Source Code Availability

Este repositorio proporciona el código fuente correspondiente de los materiales cubiertos por GPL-3.0-only. Los comandos de compilación figuran más arriba. La información de dependencias y de terceros está en [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

Si se distribuye un instalador de Windows, siguen aplicando las obligaciones de Corresponding Source de GPL-3.0.

## Third-Party Components

Las bibliotecas, SDK, fuentes, iconos, sonidos y demás recursos de terceros conservan sus derechos de autor y licencias originales. Algunos recursos aún requieren revisión manual de procedencia y no se marcan como autorizados. Consulte [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Security Policy

Consulte [SECURITY.md](SECURITY.md) para informar de vulnerabilidades de forma privada. No divulgue secretos activos ni detalles de vulnerabilidades sin corregir en un issue público.

## Disclaimer

Consulte [DISCLAIMER.md](DISCLAIMER.md).
