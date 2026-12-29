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

Plattformübergreifendes Desktop-Terminal für Kurse und Handel. Eine TSX-Oberfläche und ein Rust-Kern laufen auf nativen NSH-Hosts. Stack: NSH 0.10.1 + TSX + Rust nshm.

```sh
nsh check
nsh test
nsh run --target windows
nsh run --target macos
nsh run --target linux
```

## Funktionen

- Hauptfenster, Menüs, Live-Kurse, Kerzen, Timeshare, Tick, Optionen und Nachrichten.
- Lokale historische Daten, Watchlists, Zeichnungen, Indikatoren, Formeln und Preisalarme.
- Plattformübergreifende Desktop-Architektur: gemeinsame Oberfläche und Geschäftslogik, ohne Electron oder ein fensterfüllendes WebView.
- Die Dokumentation ist in zehn Sprachen verfügbar. Die Anwendungsoberfläche unterstützt derzeit vereinfachtes Chinesisch und Englisch.
- Der Echtzeithandel bleibt deaktiviert. Kurse und Ausführungen werden nicht mit simulierten Daten aufgefüllt.

## Plattformübergreifende Vorteile

QuantFalcon ist als plattformübergreifende Desktop-Anwendung ausgelegt. Oberfläche und Geschäftsregeln sind nicht an das Fenster-Toolkit eines einzelnen Betriebssystems gebunden.

1. **Ein Quellbaum, native Hosts.** NSH verwendet unter Windows einen Win32-Host, unter macOS einen AppKit-Host und unter Linux einen GTK-Host. Dieselbe `App.tsx`, dieselben Seiten und derselbe Rust-Kern können für diese Desktop-Ziele gebaut werden.
2. **Nativer Desktop, keine verpackte Webseite.** Das Projekt verwendet weder Electron noch Tauri, kein fensterfüllendes WebView und keine separate React-DOM-Laufzeit. Fenster, Menüs, Werkzeugleisten und Tabellen laufen auf dem nativen Desktop-Host der jeweiligen Plattform.
3. **Oberfläche getrennt vom Geschäftskern.** TSX setzt nur die Oberfläche zusammen. Kurs-Caches, Watchlists, Formeln, Indikatoren, historische Daten und Fail-Closed-Regeln liegen im Rust-Kern und müssen beim Wechsel des Desktop-Hosts nicht neu geschrieben werden.
4. **Plattformunterschiede bleiben lokal.** Windows nutzt den System-Anmeldeinformationsspeicher, den Maschinenfingerabdruck und Sound-APIs. Andere Plattformen verwenden den entsprechenden Fallback- oder Fail-Closed-Pfad. Fehlende Fähigkeiten werden nicht mit simulierten Kursen oder simulierten Ausführungen aufgefüllt.
5. **Aktueller Prüfumfang.** Windows ist das vollständig geprüfte Ziel mit Installationshinweisen. macOS und Linux werden aus demselben Quellcode und denselben NSH-Hosts gebaut. NSH stellt außerdem Entwicklungs-Hosts für Web, iOS und Android bereit; Dokumentation und Tests dieses Projekts bleiben derzeit desktoporientiert.

---

## License

This project is licensed under GNU GPL v3.0 only.

SPDX identifier: `GPL-3.0-only`

Den vollständigen Lizenztext finden Sie in [LICENSE](LICENSE).

Drittkomponenten bleiben ihren ursprünglichen Lizenzen unterworfen. Siehe [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Copyright

Copyright (C) 2026 Bevis

Das Urheberrecht verbleibt bei den jeweiligen Rechteinhabern. Beitragende behalten das Urheberrecht an ihren eigenen Beiträgen. Siehe [COPYRIGHT](COPYRIGHT) und [docs/legal/COPYRIGHT.md](docs/legal/COPYRIGHT.md).

## Open Source Policy

Materialien, die der Rechteinhaber lizenzieren darf, werden unter GNU GPL-3.0-only bereitgestellt. Jede Person darf diese Materialien gemäß dieser Lizenz nutzen, untersuchen, ändern und weitergeben.

Materialien Dritter, Ressourcen mit unbestätigter Herkunft und Komponenten, die noch eine manuelle Prüfung benötigen, werden nicht allein deshalb als GPL neu lizenziert, weil sie in diesem Repository erscheinen. Siehe [docs/legal/LICENSING.md](docs/legal/LICENSING.md).

## Commercial Use

Commercial use is permitted.

Privatpersonen und Organisationen dürfen dieses Projekt nutzen. Kopien der GPL-Software dürfen verkauft werden. Kostenpflichtiger Support sowie Bereitstellungs-, Installations- und Wartungsdienste sind ebenfalls zulässig. Siehe [docs/legal/COMMERCIAL.md](docs/legal/COMMERCIAL.md).

## Modification Policy

Die Änderung von Materialien, die unter GPL-3.0-only stehen, ist erlaubt. Wird eine geänderte Fassung an Dritte weitergegeben, muss sie weiterhin GPL-3.0 einhalten.

## Redistribution Policy

Die Weitergabe der erfassten Software, einschließlich geänderter Fassungen, ist unter den Bedingungen von GPL-3.0 erlaubt.

Modified versions distributed to others must comply with GPL-3.0 and provide the Corresponding Source as required by the license.

Bei der Weitergabe müssen Urheberrechtshinweise erhalten bleiben, die Lizenz mitgeliefert und die Rechte weitergegeben werden, die GPL-3.0 den Empfängern einräumt. Zusätzliche Beschränkungen, die GPL-3.0 widersprechen, etwa ein Verbot kommerzieller Nutzung, von Änderungen oder von Forks, sind nicht zulässig.

## Source Code Availability

Dieses Repository stellt den Corresponding Source der unter GPL-3.0-only stehenden Materialien bereit. Die Build-Befehle stehen oben. Abhängigkeiten und Hinweise zu Drittkomponenten stehen in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

Wird ein Windows-Installationsprogramm weitergegeben, gelten weiterhin die Corresponding-Source-Pflichten von GPL-3.0.

## Third-Party Components

Bibliotheken, SDKs, Schriften, Symbole, Klänge und andere Ressourcen Dritter behalten ihr ursprüngliches Urheberrecht und ihre ursprünglichen Lizenzen. Einige Ressourcen benötigen noch eine manuelle Herkunftsprüfung und gelten nicht als freigegeben. Siehe [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Security Policy

Sicherheitslücken bitte gemäß [SECURITY.md](SECURITY.md) vertraulich melden. Aktive Geheimnisse oder Details ungefixter Schwachstellen nicht in einem öffentlichen Issue veröffentlichen.

## Disclaimer

Siehe [DISCLAIMER.md](DISCLAIMER.md).
