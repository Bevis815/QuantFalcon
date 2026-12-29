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

Terminal de escritorio multiplataforma para cotizaciones y negociación. Una interfaz TSX y un núcleo Rust se ejecutan en hosts nativos de NSH. Pila: NSH 0.10.1 + TSX + Rust nshm.

```sh
nsh check
nsh test
nsh run --target windows
nsh run --target macos
nsh run --target linux
```

## Funciones

- Ventana principal, menús, cotizaciones en vivo, velas, tiempo compartido, Tick, opciones y noticias.
- Datos históricos locales, listas de seguimiento, dibujos, indicadores, fórmulas y alertas de precio.
- Arquitectura de escritorio multiplataforma: interfaz y núcleo de negocio compartidos, sin Electron ni un WebView de ventana completa.
- La documentación está disponible en diez idiomas. La interfaz de la aplicación admite actualmente chino simplificado e inglés.
- La negociación real permanece desactivada. Los precios y las ejecuciones no se rellenan con datos simulados.

## Ventajas multiplataforma

QuantFalcon está diseñado como una aplicación de escritorio multiplataforma. La interfaz y las reglas de negocio no quedan atadas al kit de ventanas de un solo sistema operativo.

1. **Un solo código fuente, varios hosts nativos.** NSH usa un host Win32 en Windows, un host AppKit en macOS y un host GTK en Linux. El mismo `App.tsx`, las mismas páginas y el mismo núcleo Rust pueden compilarse para estos destinos de escritorio.
2. **Escritorio nativo, no una página web envuelta.** El proyecto no usa Electron, Tauri, un WebView de ventana completa ni un runtime React DOM independiente. Ventanas, menús, barras de herramientas y tablas se ejecutan en el host de escritorio nativo de cada plataforma.
3. **Interfaz separada del núcleo de negocio.** TSX solo compone la interfaz. Las cachés de cotizaciones, las listas de seguimiento, las fórmulas, los indicadores, los datos históricos y las reglas de cierre ante fallo viven en el núcleo Rust, de modo que esas reglas no hay que reescribirlas al cambiar de host de escritorio.
4. **Las diferencias de plataforma se mantienen localizadas.** Windows usa el almacén de credenciales del sistema, la huella de máquina y las API de sonido. Otras plataformas usan la ruta de reserva o de cierre ante fallo correspondiente. Las capacidades ausentes no se rellenan con cotizaciones simuladas ni ejecuciones simuladas.
5. **Alcance actual de verificación.** Windows es el destino verificado por completo, con notas de instalación. macOS y Linux se construyen a partir del mismo código fuente y de los hosts NSH. NSH también ofrece hosts de desarrollo Web, iOS y Android; la documentación y las pruebas actuales de este proyecto siguen centradas en el escritorio.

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
