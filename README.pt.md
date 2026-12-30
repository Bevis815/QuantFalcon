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

Terminal de desktop multiplataforma para cotações e negociação. A interface é TSX, o núcleo de negócio é Rust e a aplicação inteira corre sobre o framework de desktop nativo NSH.

```sh
nsh check
nsh test
nsh run --target windows
nsh run --target macos
nsh run --target linux
```

## Framework

Este projeto usa **NSH 0.10.1**. Não usa Electron, Tauri nem um invólucro de browser.

| Camada | Tecnologia | Função |
| --- | --- | --- |
| Framework de desktop | NSH 0.10.1 | Janelas nativas, menus, tabuleiro, ancoragem, tabelas e empacotamento |
| Interface | TSX | Componentes de função executados no motor QuickJS |
| Núcleo de negócio | Rust nshm `quantfalcon-native` | Cotações, fórmulas, SQLite, rede e regras de falha fechada |
| Runtime | QuickJS | Sem DOM, sem Node e sem React DOM separado |

- Não existe um projeto frontend `package.json` / npm.
- A interface chama as APIs do framework através de `nsh`, `nsh/base` e `nsh/desktop`.
- As capacidades nativas entram no núcleo Rust através de `import { Core } from "quantfalcon-native"`.
- O host do Windows é Win32, o do macOS é AppKit e o do Linux é GTK.

## Funcionalidades

- Janela principal, menus, cotações em tempo real, candles, timeshare, Tick, opções e notícias.
- Dados históricos locais, listas de observação, desenhos, indicadores, fórmulas e alertas de preço.
- Arquitetura de desktop multiplataforma: interface e núcleo de negócio compartilhados, sem Electron nem WebView de janela inteira.
- A documentação e a interface da aplicação estão disponíveis em dez idiomas: chinês simplificado, chinês tradicional, English, 日本語, 한국어, Français, Deutsch, Español, Português e Русский.
- Tabuleiro do sistema no macOS, Windows e Linux: fechar a janela principal mantém o QuantFalcon no tabuleiro; o ícone do tabuleiro, o ícone da Dock/barra de tarefas ou um segundo arranque restauram a janela.
- A negociação real permanece desativada. Preços e execuções não são preenchidos com dados simulados.

## Vantagens multiplataforma

O QuantFalcon foi concebido como uma aplicação de desktop multiplataforma. A interface e as regras de negócio não ficam presas ao kit de janelas de um único sistema operacional.

1. **Um único código-fonte, vários hosts nativos.** O NSH usa um host Win32 no Windows, um host AppKit no macOS e um host GTK no Linux. O mesmo `App.tsx`, as mesmas páginas e o mesmo núcleo Rust podem ser compilados para esses alvos de desktop.
2. **Desktop nativo, e não uma página web encapsulada.** O projeto não usa Electron, Tauri, WebView de janela inteira nem um runtime React DOM separado. Janelas, menus, barras de ferramentas e tabelas correm no host de desktop nativo de cada plataforma.
3. **Interface separada do núcleo de negócio.** O TSX apenas compõe a interface. Caches de cotações, listas de observação, fórmulas, indicadores, dados históricos e regras de falha fechada ficam no núcleo Rust, pelo que essas regras não precisam de ser reescritas quando o host de desktop muda.
4. **As diferenças de plataforma permanecem localizadas.** O Windows usa o armazenamento de credenciais do sistema, a impressão digital da máquina e as APIs de som. Outras plataformas usam o caminho de fallback ou de falha fechada correspondente. Capacidades em falta não são preenchidas com cotações simuladas nem execuções simuladas.
5. **Âmbito atual de verificação.** O Windows é o alvo totalmente verificado, com notas de instalação. macOS e Linux são compilados a partir do mesmo código-fonte e dos hosts NSH. O NSH também oferece hosts de desenvolvimento Web, iOS e Android; a documentação e os testes atuais deste projeto continuam centrados no desktop.

## Build and Packaging

O empacotamento é feito com `make`; execute `make help` para a lista completa de alvos.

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

Como funciona o empacotamento multiplataforma:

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

Requisitos: `nsh` 0.10.1, uma toolchain Rust, `cargo-zigbuild`, `zig` e `python3`; `make icons` precisa ainda de Pillow. `make doctor` indica as peças em falta.

---

## License

This project is licensed under GNU GPL v3.0 only.

SPDX identifier: `GPL-3.0-only`

Consulte [LICENSE](LICENSE) para o texto completo da licença.

Os componentes de terceiros permanecem sujeitos às respetivas licenças originais. Consulte [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Copyright

Copyright (C) 2026 Bevis

Os direitos de autor permanecem com os respetivos titulares. Os contribuidores conservam os direitos de autor das suas contribuições originais. Consulte [COPYRIGHT](COPYRIGHT) e [docs/legal/COPYRIGHT.md](docs/legal/COPYRIGHT.md).

## Open Source Policy

Os materiais que o titular dos direitos pode licenciar são disponibilizados sob GNU GPL-3.0-only. Qualquer pessoa pode usar, estudar, modificar e partilhar esses materiais nos termos dessa licença.

Materiais de terceiros, recursos com proveniência não confirmada e componentes que ainda exigem revisão manual não são relicendiados como GPL só por aparecerem neste repositório. Consulte [docs/legal/LICENSING.md](docs/legal/LICENSING.md).

## Commercial Use

Commercial use is permitted.

Particulares e organizações podem usar este projeto. Cópias do software GPL podem ser vendidas. Também são permitidos serviços pagos de suporte, implantação, instalação e manutenção. Consulte [docs/legal/COMMERCIAL.md](docs/legal/COMMERCIAL.md).

## Modification Policy

É permitido modificar os materiais cobertos por GPL-3.0-only. Se uma versão modificada for distribuída a terceiros, deve continuar a cumprir a GPL-3.0.

## Redistribution Policy

A redistribuição do software coberto, incluindo versões modificadas, é permitida nas condições da GPL-3.0.

Modified versions distributed to others must comply with GPL-3.0 and provide the Corresponding Source as required by the license.

A distribuição deve preservar os avisos de direitos de autor, incluir a licença e transmitir os direitos que a GPL-3.0 concede aos destinatários. Não são permitidas restrições adicionais que conflituem com a GPL-3.0, como a proibição de uso comercial, modificação ou forks.

## Source Code Availability

Este repositório fornece o código-fonte correspondente dos materiais cobertos por GPL-3.0-only. Os comandos de compilação estão acima. As informações de dependências e de terceiros estão em [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

Se um instalador Windows for distribuído, as obrigações de Corresponding Source da GPL-3.0 continuam a aplicar-se.

## Third-Party Components

Bibliotecas, SDKs, tipos de letra, ícones, sons e outros recursos de terceiros conservam os respetivos direitos de autor e licenças originais. Alguns recursos ainda exigem revisão manual de proveniência e não estão marcados como autorizados. Consulte [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## Security Policy

Consulte [SECURITY.md](SECURITY.md) para reportar vulnerabilidades em privado. Não divulgue segredos ativos nem detalhes de vulnerabilidades por corrigir num issue público.

## Disclaimer

Consulte [DISCLAIMER.md](DISCLAIMER.md).
