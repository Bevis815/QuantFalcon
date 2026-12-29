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

クロスプラットフォームのデスクトップ相場・取引端末です。同一の TSX 画面と Rust の業務コアを、NSH のネイティブホスト上で実行します。技術スタック：NSH 0.10.1 + TSX + Rust nshm。

```sh
nsh check
nsh test
nsh run --target windows
nsh run --target macos
nsh run --target linux
```

## 機能

- メインウィンドウ、メニュー、リアルタイム相場、ローソク足、分足、Tick、オプション、ニュース。
- ローカル履歴データ、ウォッチリスト、描画、指標、フォーミュラ、価格アラート。
- クロスプラットフォームのデスクトップ構成。画面と業務コアを共有し、Electron やウィンドウ全体の WebView は使いません。
- ドキュメントは 10 言語で提供します。アプリ画面は現在、簡体字中国語と英語に対応しています。
- 実取引は無効のままです。価格や約定を模擬データで埋めることはありません。

## クロスプラットフォームの利点

QuantFalcon はクロスプラットフォームのデスクトップ構成として設計されており、画面と業務ルールは特定 OS のウィンドウツールキットに固定されていません。

1. **一つのソース、複数のネイティブホスト。** NSH は Windows で Win32、macOS で AppKit、Linux で GTK のホストを使います。同じ `App.tsx`、画面、Rust コアをこれらのデスクトップ対象向けにビルドできます。
2. **ネイティブデスクトップであり、ウェブの包みではありません。** Electron、Tauri、ウィンドウ全体の WebView、独立した React DOM ランタイムは使いません。ウィンドウ、メニュー、ツールバー、表は各プラットフォームのネイティブデスクトップホストで動きます。
3. **画面と業務コアの分離。** TSX は画面の組み立てだけを担当します。相場キャッシュ、ウォッチリスト、フォーミュラ、指標、履歴データ、フェイルクローズ規則は Rust コアにあり、デスクトップホストが変わってもこれらの規則を書き直す必要はありません。
4. **プラットフォーム差は局所化。** Windows ではシステムの資格情報ストア、マシンフィンガープリント、音声 API を使います。他のプラットフォームでは対応する縮退またはフェイルクローズ経路を使い、欠けた機能を模擬相場や模擬約定で埋めません。
5. **現在の検証範囲。** Windows が、インストール手順まで含めて完全に検証されている対象です。macOS と Linux は同じソースと NSH ホストからビルドします。NSH は Web、iOS、Android の開発ホストも提供しますが、本プロジェクトの現行ドキュメントとテストはデスクトップ中心です。

---

## License

This project is licensed under GNU GPL v3.0 only.

SPDX identifier: `GPL-3.0-only`

完全なライセンス本文は [LICENSE](LICENSE) を参照してください。

第三者コンポーネントはそれぞれの元のライセンスに従います。詳細は [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) を参照してください。

## Copyright

Copyright (C) 2026 Bevis

著作権は各権利者に帰属します。貢献者は自身のオリジナルな貢献の著作権を保持します。詳細は [COPYRIGHT](COPYRIGHT) および [docs/legal/COPYRIGHT.md](docs/legal/COPYRIGHT.md) を参照してください。

## Open Source Policy

著作権者が許諾できる材料は GNU GPL-3.0-only で提供されます。このライセンスに従う限り、誰でも利用、学習、改変、共有できます。

第三者の材料、出所が未確認の資産、人手による確認が必要なコンポーネントは、このリポジトリに含まれているという理由だけでは GPL に再許諾されません。詳細は [docs/legal/LICENSING.md](docs/legal/LICENSING.md) を参照してください。

## Commercial Use

Commercial use is permitted.

個人も組織も本プロジェクトを利用できます。GPL ソフトウェアの複製を販売すること、有償サポート、導入、インストール、保守サービスを提供することもできます。詳細は [docs/legal/COMMERCIAL.md](docs/legal/COMMERCIAL.md) を参照してください。

## Modification Policy

GPL-3.0-only の対象材料の改変は許可されます。改変版を他者へ配布する場合は、引き続き GPL-3.0 に従う必要があります。

## Redistribution Policy

対象ソフトウェアおよびその改変版は、GPL-3.0 の条件のもとで再配布できます。

Modified versions distributed to others must comply with GPL-3.0 and provide the Corresponding Source as required by the license.

配布時は著作権表示を保持し、ライセンスを提供し、GPL-3.0 が受領者に与える権利を引き継がなければなりません。商用利用、改変、フォークの禁止など、GPL-3.0 と衝突する追加制限は認められません。

## Source Code Availability

本リポジトリは GPL-3.0-only 対象材料の対応ソースを提供します。ビルド方法は上記のコマンドを参照してください。依存関係と第三者情報は [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) にあります。

Windows インストーラーを配布する場合も、GPL-3.0 の Corresponding Source 義務を満たす必要があります。

## Third-Party Components

第三者のライブラリ、SDK、フォント、アイコン、音声、その他の資源は、元の著作権とライセンスを保持します。一部の資産は出所確認が未了であり、適合確認済みとは扱えません。詳細は [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) を参照してください。

## Security Policy

脆弱性は [SECURITY.md](SECURITY.md) に従い非公開で報告してください。有効な秘密情報や未修正の脆弱性の詳細を公開 Issue に書かないでください。

## Disclaimer

[DISCLAIMER.md](DISCLAIMER.md) を参照してください。
