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

크로스플랫폼 데스크톱 시세·거래 단말입니다. 하나의 TSX 인터페이스와 하나의 Rust 업무 코어가 NSH 네이티브 호스트에서 실행됩니다. 기술 스택: NSH 0.10.1 + TSX + Rust nshm.

```sh
nsh check
nsh test
nsh run --target windows
nsh run --target macos
nsh run --target linux
```

## 기능

- 메인 창, 메뉴, 실시간 시세, 캔들, 분봉, Tick, 옵션 및 뉴스.
- 로컬 과거 데이터, 관심 종목, 그리기, 지표, 수식, 가격 알림.
- 크로스플랫폼 데스크톱 구조: 화면과 업무 코어를 공유하며 Electron이나 전체 창 WebView를 사용하지 않습니다.
- 문서는 10개 언어로 제공합니다. 앱 화면은 현재 중국어 간체와 영어를 지원합니다.
- 실거래는 꺼진 상태로 유지됩니다. 가격과 체결을 모의 데이터로 채우지 않습니다.

## 크로스플랫폼 장점

QuantFalcon은 크로스플랫폼 데스크톱 구조로 설계되었으며, 화면과 업무 규칙은 특정 운영체제의 창 도구 키트에 묶여 있지 않습니다.

1. **하나의 소스, 여러 네이티브 호스트.** NSH는 Windows에서 Win32 호스트, macOS에서 AppKit 호스트, Linux에서 GTK 호스트를 사용합니다. 동일한 `App.tsx`, 페이지, Rust 코어를 이 데스크톱 대상으로 빌드할 수 있습니다.
2. **네이티브 데스크톱이며, 웹 페이지를 감싼 형태가 아닙니다.** Electron, Tauri, 전체 창 WebView, 별도의 React DOM 런타임을 사용하지 않습니다. 창, 메뉴, 도구 모음, 표는 각 플랫폼의 네이티브 데스크톱 호스트에서 동작합니다.
3. **화면과 업무 코어의 분리.** TSX는 화면 구성만 담당합니다. 시세 캐시, 관심 종목, 수식, 지표, 과거 데이터, 실패 시 차단 규칙은 Rust 코어에 있으므로 데스크톱 호스트가 바뀌어도 이 규칙을 다시 작성할 필요가 없습니다.
4. **플랫폼 차이는 국소적으로 처리합니다.** Windows에서는 시스템 자격 증명 저장소, 머신 지문, 사운드 API를 사용합니다. 다른 플랫폼은 해당 축소 또는 실패 시 차단 경로를 사용하며, 빠진 기능을 모의 시세나 모의 체결로 채우지 않습니다.
5. **현재 검증 범위.** Windows가 설치 안내까지 포함해 완전히 검증된 대상입니다. macOS와 Linux는 동일한 소스와 NSH 호스트로 빌드합니다. NSH는 Web, iOS, Android 개발 호스트도 제공하지만, 이 프로젝트의 현재 문서와 테스트는 데스크톱 중심입니다.

---

## License

This project is licensed under GNU GPL v3.0 only.

SPDX identifier: `GPL-3.0-only`

전체 라이선스 본문은 [LICENSE](LICENSE)를 확인하십시오.

서드파티 구성 요소는 각자의 원래 라이선스를 따릅니다. 자세한 내용은 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)를 확인하십시오.

## Copyright

Copyright (C) 2026 Bevis

저작권은 각 권리자에게 있습니다. 기여자는 자신의 독창적 기여에 대한 저작권을 유지합니다. [COPYRIGHT](COPYRIGHT) 및 [docs/legal/COPYRIGHT.md](docs/legal/COPYRIGHT.md)를 확인하십시오.

## Open Source Policy

저작권자가 허락할 수 있는 자료는 GNU GPL-3.0-only로 제공됩니다. 이 라이선스를 지키는 한 누구든지 사용, 학습, 수정, 공유할 수 있습니다.

서드파티 자료, 출처가 확인되지 않은 자산, 수동 검토가 필요한 구성 요소는 이 저장소에 있다는 이유만으로 GPL로 재라이선스되지 않습니다. [docs/legal/LICENSING.md](docs/legal/LICENSING.md)를 확인하십시오.

## Commercial Use

Commercial use is permitted.

개인과 조직 모두 이 프로젝트를 사용할 수 있습니다. GPL 소프트웨어 사본을 판매할 수 있으며, 유료 지원, 배포, 설치, 유지보수 서비스도 제공할 수 있습니다. [docs/legal/COMMERCIAL.md](docs/legal/COMMERCIAL.md)를 확인하십시오.

## Modification Policy

GPL-3.0-only로 보호되는 자료의 수정은 허용됩니다. 수정본을 다른 사람에게 배포하는 경우 계속 GPL-3.0을 준수해야 합니다.

## Redistribution Policy

보호되는 소프트웨어와 그 수정본은 GPL-3.0 조건에 따라 재배포할 수 있습니다.

Modified versions distributed to others must comply with GPL-3.0 and provide the Corresponding Source as required by the license.

배포 시 저작권 고지를 유지하고, 라이선스를 제공하며, GPL-3.0이 수신자에게 부여한 권리를 전달해야 합니다. 상업적 사용, 수정, Fork 금지처럼 GPL-3.0과 충돌하는 추가 제한은 허용되지 않습니다.

## Source Code Availability

이 저장소는 GPL-3.0-only로 보호되는 자료의 해당 소스를 제공합니다. 빌드 방법은 위 명령을 참고하십시오. 의존성과 서드파티 정보는 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)에 있습니다.

Windows 설치 프로그램을 배포하는 경우에도 GPL-3.0의 Corresponding Source 의무를 충족해야 합니다.

## Third-Party Components

서드파티 라이브러리, SDK, 글꼴, 아이콘, 사운드 및 기타 자원은 원래의 저작권과 라이선스를 유지합니다. 일부 자산은 출처 검토가 끝나지 않았으며 준수 확인이 완료된 것으로 보지 않습니다. [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)를 확인하십시오.

## Security Policy

보안 취약점은 [SECURITY.md](SECURITY.md)에 따라 비공개로 보고하십시오. 유효한 비밀 정보나 수정되지 않은 취약점의 세부 내용을 공개 Issue에 올리지 마십시오.

## Disclaimer

[DISCLAIMER.md](DISCLAIMER.md)를 확인하십시오.
