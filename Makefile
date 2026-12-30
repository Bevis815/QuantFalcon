SHELL := /bin/bash
.DEFAULT_GOAL := help

APP             := QuantFalcon
NSH             ?= nsh
CARGO           ?= cargo
ZIG             ?= zig
PYTHON          ?= python3
VERSION         := $(shell sed -n 's/.*"version"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' nsh.json | head -1)
GIT_SHA         := $(shell git rev-parse --short HEAD 2>/dev/null || echo unknown)
HOST_OS         := $(shell uname -s)
HOST_ARCH       := $(shell uname -m)
DIST            ?= dist
OUT             ?= .nsh/out
ICON_SRC        := src/assets/brand/quantfalcon.png
WINDOWS_ICO     := packaging/windows/quantfalcon.ico
WINDOWS_RC      := packaging/windows/quantfalcon.rc
WINDOWS_RES     := .nsh/windows/quantfalcon.res
LINUX_SYSROOT   ?= .nsh/linux-sysroot
ZIG_CARGO       := $(CURDIR)/scripts/zig-cargo
WINDOWS_TARGET  ?= x86_64-pc-windows-gnu
LINUX_TARGET    ?= x86_64-unknown-linux-gnu.2.39

MACOS_APP       := $(DIST)/$(APP).app
MACOS_ZIP       := $(DIST)/$(APP)-$(VERSION)-macos-$(HOST_ARCH).zip
MACOS_DMG       := $(DIST)/$(APP)-$(VERSION)-macos-$(HOST_ARCH).dmg
WINDOWS_EXE     := $(DIST)/$(APP)-$(VERSION)-windows-x86_64.exe
WINDOWS_ZIP     := $(DIST)/$(APP)-$(VERSION)-windows-x86_64.zip
WINDOWS_RUNNER_CACHE := .nsh/rust-describe/target/x86_64-pc-windows-msvc/runner/nsh-app-quantfalcon-native-windows-app.exe
WINDOWS_RUNNER_ZIG   := .nsh/rust-describe/target/x86_64-pc-windows-gnu/runner/nsh-app-quantfalcon-native-windows-app.exe
LINUX_ARCH      := $(shell if [ "$(HOST_OS)" = "Linux" ]; then echo "$(HOST_ARCH)"; else echo "x86_64"; fi)
LINUX_TAR       := $(DIST)/$(APP)-$(VERSION)-linux-$(LINUX_ARCH).tar.gz

# All packaging commands go through the Zig-aware cargo wrapper so nsh's
# generated runner builds are stable across targets (and fingerprint-cached).
ifeq ($(HOST_OS),Darwin)
NSH_CARGO       := CARGO=$(ZIG_CARGO)
HOST_PACKAGE_TARGETS := package-macos package-macos-dmg
DIST_TARGETS    := package-macos package-macos-dmg package-windows package-linux package-linux-deb
else ifeq ($(HOST_OS),Linux)
NSH_CARGO       := CARGO=$(ZIG_CARGO)
HOST_PACKAGE_TARGETS := package-linux
DIST_TARGETS    := package-linux package-linux-deb package-windows
else
# nsh.exe cannot execute the bash zig-cargo wrapper. A Windows host already
# builds the Windows runner with the native cargo toolchain.
NSH_CARGO       :=
PYTHON          := python
HOST_PACKAGE_TARGETS := package-windows
DIST_TARGETS    := package-windows
endif

.PHONY: help doctor version check test verify build build-debug dev run icons \
	windows-res linux-sysroot package package-macos package-macos-dmg \
	package-windows installer-windows installer-macos package-linux package-linux-deb \
	cross-windows cross-linux dist clean-dist clean-sysroot clean

help:
	@printf '%s\n' \
	  'QuantFalcon build and packaging targets' \
	  '' \
	  '  make doctor                Check the toolchains and packaging helpers' \
	  '  make version               Print the app version and git commit' \
	  '  make check                 Type-check TSX and Rust (nsh check)' \
	  '  make test                  Run the app tests headless (nsh test)' \
	  '  make verify                check + test + release bundle' \
	  '  make build                 Bundle the app (release, .nsh/out)' \
	  '  make build-debug           Bundle the app (debug, .nsh/out)' \
	  '  make dev                   Run the app with hot reload (dev host)' \
	  '  make run                   Run the release build in the dev host (ARGS=...)' \
	  '' \
	  '  make icons                 Regenerate the Windows .ico from quantfalcon.png' \
	  '  make windows-res           Compile the Windows icon/version/manifest with zig rc' \
	  '  make linux-sysroot         Fetch the Ubuntu GTK4 sysroot used by Zig Linux builds' \
	  '' \
	  '  make package               Package for this host (macOS: .app + .dmg)' \
	  '  make package-macos         macOS .app, ad-hoc signed zip (macOS host; no bundled data)' \
	  '  make package-macos-dmg     macOS .dmg (macOS host; no bundled data, prefer installer-macos)' \
	  '  make package-windows       Windows x86_64 .exe/.zip (zig cross build, any host)' \
	  '  make installer-windows     Windows setup exe with bundled data (ext/quantfalcon-native/private/data, Inno Setup 6)' \
	  '  make installer-macos       macOS dmg with bundled data (ext/quantfalcon-native/private/data, macOS host)' \
	  '  make package-linux         Linux x86_64 .tar.gz (zig cross build off Linux)' \
	  '  make package-linux-deb     Linux .deb besides .tar.gz (same runner as above)' \
	  '  make cross-windows         Alias of package-windows (Zig cross build)' \
	  '  make cross-linux           Alias of package-linux (Zig cross build off Linux)' \
	  '  make dist                  All packages this host can produce, in dist/' \
	  '  make clean-dist            Remove dist/' \
	  '  make clean-sysroot         Remove the downloaded Linux sysroot' \
	  '  make clean                 Remove dist/ and generated .nsh build caches' \
	  '' \
	  'Variables: DIST=dist OUT=.nsh/out LINUX_SYSROOT=.nsh/linux-sysroot' \
	  '           WINDOWS_TARGET=x86_64-pc-windows-gnu' \
	  '           LINUX_TARGET=x86_64-unknown-linux-gnu.2.39'

doctor:
	@printf 'app:            %s %s (%s)\n' '$(APP)' '$(VERSION)' '$(GIT_SHA)'
	@printf 'host:           %s %s\n' '$(HOST_OS)' '$(HOST_ARCH)'
	@printf 'nsh:            %s\n' "$$($(NSH) --version 2>/dev/null || echo missing)"
	@printf 'cargo:          %s\n' "$$($(CARGO) --version 2>/dev/null || echo missing)"
	@printf 'rustc:          %s\n' "$$(rustc --version 2>/dev/null || echo missing)"
	@printf 'zig:            %s\n' "$$($(ZIG) version 2>/dev/null || echo missing)"
	@printf 'cargo-zigbuild: %s\n' "$$(command -v cargo-zigbuild || echo missing)"
	@printf 'pkg-config:     %s\n' "$$(command -v pkg-config || echo missing)"
	@printf 'python3:        %s\n' "$$(command -v $(PYTHON) || echo missing)"
	@printf 'zip:            %s\n' "$$(command -v zip || echo missing)"
	@printf 'ditto:          %s\n' "$$(command -v ditto || echo missing)"
	@printf 'hdiutil:        %s\n' "$$(command -v hdiutil || echo missing)"
	@printf 'codesign:       %s\n' "$$(command -v codesign || echo missing)"
	@printf 'linux sysroot:  %s\n' "$$(test -f '$(LINUX_SYSROOT)/.complete' && echo '$(LINUX_SYSROOT)' || echo 'missing (make linux-sysroot)')"
	@printf 'windows res:    %s\n' "$$(test -f '$(WINDOWS_RES)' && echo '$(WINDOWS_RES)' || echo 'not built (make windows-res)')"
	@printf 'rust targets:\n'
	@rustup target list --installed 2>/dev/null | sed 's/^/  /' || true

version:
	@printf '%s %s %s\n' '$(APP)' '$(VERSION)' '$(GIT_SHA)'

check:
	$(NSH) check

test:
	$(NSH) test

verify: check test build

build:
	$(NSH) build --release -o $(OUT)

build-debug:
	$(NSH) build -o $(OUT)

dev:
	$(NSH) dev $(ARGS)

run:
	$(NSH) run --release $(ARGS)

icons:
	$(PYTHON) scripts/make-icons.py --logo $(ICON_SRC) --out $(WINDOWS_ICO)

windows-res: $(WINDOWS_RES)

$(WINDOWS_RES): $(WINDOWS_RC) $(WINDOWS_ICO) packaging/windows/quantfalcon.manifest
	@mkdir -p "$(dir $(WINDOWS_RES))"
	@command -v $(ZIG) >/dev/null || { printf '%s\n' 'windows-res: zig not found' >&2; exit 2; }
	cd packaging/windows && $(ZIG) rc -fo "$(abspath $(WINDOWS_RES))" quantfalcon.rc
	@printf 'windows-res: %s\n' '$(WINDOWS_RES)'

linux-sysroot:
	$(PYTHON) scripts/linux-sysroot.py --dest '$(LINUX_SYSROOT)'

package: $(HOST_PACKAGE_TARGETS)

package-macos:
ifeq ($(HOST_OS),Darwin)
	$(NSH_CARGO) $(NSH) package --target macos --out '$(DIST)'
	@if command -v codesign >/dev/null; then codesign --force --deep --sign - '$(MACOS_APP)' >/dev/null; fi
	@rm -f '$(MACOS_ZIP)'
	@ditto -c -k --sequesterRsrc --keepParent '$(MACOS_APP)' '$(MACOS_ZIP)'
	@printf 'package-macos: %s\n' '$(MACOS_ZIP)'
else
	@printf '%s\n' 'package-macos requires macOS (host is $(HOST_OS))' >&2
	@exit 2
endif

package-macos-dmg: package-macos
ifeq ($(HOST_OS),Darwin)
	@command -v hdiutil >/dev/null || { printf '%s\n' 'package-macos-dmg: hdiutil not found' >&2; exit 2; }
	@rm -f '$(MACOS_DMG)'
	@hdiutil create -volname '$(APP)' -srcfolder '$(MACOS_APP)' -ov -format UDZO '$(MACOS_DMG)' >/dev/null
	@printf 'package-macos-dmg: %s\n' '$(MACOS_DMG)'
else
	@printf '%s\n' 'package-macos-dmg requires macOS (host is $(HOST_OS))' >&2
	@exit 2
endif

package-windows: windows-res
	@# The wrapper embeds $(WINDOWS_RES) through target rustflags, which
	@# nsh's build cache cannot see. When the resource is newer than the
	@# cached runner, drop the cache record and the executable so nsh and
	@# cargo relink it with the current icon/version/manifest.
	@if [ ! -f '$(WINDOWS_RUNNER_CACHE)' ] || [ '$(WINDOWS_RES)' -nt '$(WINDOWS_RUNNER_CACHE)' ]; then \
	  rm -f .nsh/rust-describe/.built/*windows-app*.json \
	    '$(WINDOWS_RUNNER_CACHE)' '$(WINDOWS_RUNNER_ZIG)'; \
	fi
	$(NSH_CARGO) $(NSH) package --target windows --out '$(DIST)'
	@cp -f '$(DIST)/$(APP).zip' '$(WINDOWS_ZIP)'
	@cp -f '$(DIST)/$(APP)/$(APP).exe' '$(WINDOWS_EXE)'
	@printf 'package-windows: %s\n' '$(WINDOWS_ZIP)'
	@printf 'package-windows: %s\n' '$(WINDOWS_EXE)'

installer-windows:
	$(PYTHON) tools/build-windows-installer.py --dist-dir '$(DIST)'

installer-macos:
ifeq ($(HOST_OS),Darwin)
	$(NSH_CARGO) $(PYTHON) tools/build-macos-installer.py --dist-dir '$(DIST)'
else
	@printf '%s\n' 'installer-macos requires macOS (host is $(HOST_OS))' >&2
	@exit 2
endif

ifeq ($(HOST_OS),Linux)
package-linux:
	$(NSH_CARGO) $(NSH) package --target linux --out '$(DIST)'
	@cp -f '$(DIST)/$(APP).tar.gz' '$(LINUX_TAR)'
	@printf 'package-linux: %s\n' '$(LINUX_TAR)'

package-linux-deb:
	$(NSH_CARGO) $(NSH) package --target linux --format deb --out '$(DIST)'
	@cp -f '$(DIST)/$(APP).tar.gz' '$(LINUX_TAR)'
	@printf 'package-linux-deb: packages in %s\n' '$(DIST)'
else
package-linux: linux-sysroot
	$(NSH_CARGO) $(NSH) package --target linux --out '$(DIST)'
	@cp -f '$(DIST)/$(APP).tar.gz' '$(LINUX_TAR)'
	@printf 'package-linux: %s\n' '$(LINUX_TAR)'

package-linux-deb: linux-sysroot
	$(NSH_CARGO) $(NSH) package --target linux --format deb --out '$(DIST)'
	@cp -f '$(DIST)/$(APP).tar.gz' '$(LINUX_TAR)'
	@printf 'package-linux-deb: packages in %s\n' '$(DIST)'
endif

cross-windows: package-windows

cross-linux: package-linux

dist: $(DIST_TARGETS)
	@printf 'dist: artifacts in %s\n' '$(DIST)'
	@ls -lh '$(DIST)' 2>/dev/null || true

clean-dist:
	rm -rf '$(DIST)'

clean-sysroot:
	rm -rf '$(LINUX_SYSROOT)'

clean: clean-dist
	rm -rf '$(OUT)' .nsh/rust-describe .nsh/windows
