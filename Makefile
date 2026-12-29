# Sténo — local build (PLAN §14). Main targets:
#   make install    builds everything and installs the app, the CLI and the audio models
#                   (macOS: signed Khairan.app; Linux: ~/.local, desktop entry, no sudo)
#   make deps       Linux: installs the build packages (apt, asks for sudo)
#   make deb        Linux: Debian/Ubuntu package (target/release/bundle/deb/)
#   make test       all tests: Rust (unit, functional, acceptance, perf), UI, e2e
#   make test-e2e   Playwright e2e (mock + real: UI → khairan serve → core → fake agent)
#   make serve      UI + real core in a browser: the address it prints (with its API token)
#   make dev        app in development mode (UI hot reload)
#   make simulate   replays the sample daily through the whole pipeline (fake agent, no Mac or subscription)

SHELL := /bin/bash
UNAME := $(shell uname -s)
ARCH := $(shell uname -m)
TRIPLE := $(shell rustc -vV | sed -n 's/host: //p')
# Windows (Git Bash / MSYS2 `make`): Tauri looks for `binaries/<name>-<triple>.exe`, and Cargo
# writes `<name>.exe`. The audio sidecar and the local AI helper build there (docs/HANDOFF.md,
# Windows).
EXE := $(if $(filter MINGW% MSYS% CYGWIN%,$(UNAME)),.exe,)
APP_DIR ?= /Applications
# macOS: how the installed app is signed (hardened runtime, and what it may still use).
CODESIGN_HARDENED := --options runtime --entitlements app/src-tauri/macos/Khairan.entitlements
BIN_DIR ?= $(HOME)/.local/bin
# Linux: the app and its sidecar go in $(LIB_DIR), the desktop entry and icons in $(DATA_DIR).
LIB_DIR ?= $(HOME)/.local/lib/khairan
DATA_DIR ?= $(HOME)/.local/share
SIDECAR := app/src-tauri/binaries/khairan-audio-$(TRIPLE)$(EXE)
# Local AI helper (crates/khairan-llm, llama.cpp): its Cargo binary is khairan-llm-runner, installed
# as khairan-llm (see AGENTS.md, pitfalls). On x86-64 it is built for AVX2 CPUs (2013 and later);
# `khairan doctor` tells an older CPU apart. Apple Silicon: Metal, chosen by the crate. The same
# GGML_* variables work with MSVC on Windows: llama-cpp-sys-2 hands them to CMake as they are, and
# ggml turns them into `/arch:AVX2` and its feature macros.
LLM := app/src-tauri/binaries/khairan-llm-$(TRIPLE)$(EXE)
LLM_FLAGS := $(if $(filter x86_64 amd64,$(ARCH)),GGML_AVX=ON GGML_AVX2=ON GGML_FMA=ON GGML_F16C=ON GGML_BMI2=ON GGML_SSE42=ON,)
TAURI := app/ui/node_modules/.bin/tauri
# Everything that is installed or packaged builds with --locked: exactly the dependencies of
# Cargo.lock, or the build fails.
# `make app PROFILE=debug` builds the sidecar, the local AI helper and the app unoptimized: CI
# uses it to check that the macOS app builds, in a fraction of the release profile's time
# (Cargo.toml: thin LTO, one codegen unit). Releases, `make install` and `make deb` stay release.
# Set on the command line only: an environment variable named PROFILE is ignored.
PROFILE := release
ifeq ($(filter release debug,$(PROFILE)),)
$(error PROFILE must be release or debug, not "$(PROFILE)")
endif
ifneq ($(filter install deb,$(MAKECMDGOALS)),)
ifneq ($(PROFILE),release)
$(error make install and make deb build the release profile: drop PROFILE=$(PROFILE))
endif
endif
CARGO_PROFILE := $(if $(filter release,$(PROFILE)),--release,)
# The helpers and the CLI: how they are built, and where Cargo writes them. On Windows they take the C runtime in
# (+crt-static), as Tauri does for the app: otherwise they need Microsoft's Visual C++ package (VCRUNTIME140.dll),
# which a computer may not have, and none of them starts there. sherpa-onnx's library is made that way too, and
# llama.cpp has switches of its own. `--target` keeps the flag off the build scripts and the rest of the workspace
# (not in .cargo/config.toml).
PROGRAM_ENV := $(if $(EXE),RUSTFLAGS="$$RUSTFLAGS -C target-feature=+crt-static",)
PROGRAM_TARGET := $(if $(EXE),--target $(TRIPLE),)
PROGRAMS := target/$(if $(EXE),$(TRIPLE)/,)$(PROFILE)
LLM_FLAGS += $(if $(EXE),LLAMA_STATIC_CRT=1 CMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded,)

# Linux sidecar: the sherpa-onnx library (ONNX Runtime included) is downloaded beforehand with
# curl or wget, which follow the system network settings (proxy, certificate authorities).
SHERPA_VERSION := $(shell sed -n '/^name = "sherpa-onnx-sys"/{n;s/version = "\(.*\)"/\1/p;}' Cargo.lock)
SHERPA_ARCH := $(if $(filter aarch64 arm64,$(ARCH)),aarch64,x64)
SHERPA_ARCHIVE_DIR := $(CURDIR)/target/sherpa-onnx
SHERPA_ARCHIVE := $(SHERPA_ARCHIVE_DIR)/sherpa-onnx-v$(SHERPA_VERSION)-linux-$(SHERPA_ARCH)-static-lib.tar.bz2
# SHA-256 of each archive, by version and architecture: checked before the archive is used.
SHERPA_SHA256 := $(CURDIR)/crates/khairan-audio-linux/sherpa-onnx.sha256

# Debian / Ubuntu build packages (Tauri, PulseAudio, WebRTC echo cancellation).
APT_PACKAGES := build-essential pkg-config curl git patch clang libclang-dev meson ninja-build cmake \
  libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev libpulse-dev
PKG_CONFIG_LIBS := webkit2gtk-4.1 gtk+-3.0 ayatana-appindicator3-0.1 librsvg-2.0 libpulse
# bindgen (the WebRTC echo cancellation bindings) loads libclang while building, where clang-sys
# looks for it: LIBCLANG_PATH, else these folders (libclang-dev on Debian / Ubuntu).
LIBCLANG_GLOBS ?= /usr/lib/libclang*.so* /usr/lib/*/libclang*.so* /usr/lib/llvm-*/lib/libclang*.so* \
  /usr/lib64/libclang*.so* /usr/local/lib/libclang*.so*

.PHONY: deps deb test-swift swift-resolved echo-canceller all install uninstall check-prereqs check-no-package ui sidecar sidecar-placeholder llm cli app models test test-rust test-ui test-e2e serve dev simulate fixtures clean mcp-config

all: app cli

# Oldest Node.js accepted: the latest 26.x security release (https://nodejs.org/en/blog/vulnerability).
# Raise it when a newer security release comes out.
NODE_MIN := 26.13.1

# Each failure says what is missing, why it is needed and how to install it.
check-prereqs:
	@command -v cargo >/dev/null || { \
	  echo "❌ Rust is missing (it builds the core, the app and the CLI)."; \
	  echo "   Install it: curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"; \
	  echo "   then open a new terminal and run the command again."; exit 1; }
	@command -v npm >/dev/null || { \
	  echo "❌ Node.js 26 is missing (it builds the interface)."; \
	  if [ "$(UNAME)" = Darwin ]; then echo "   Install it: brew install node@26   (or https://nodejs.org)"; \
	  else echo "   Install it from https://nodejs.org, or with nvm: nvm install 26"; fi; exit 1; }
	@# One line: inside the quotes, a backslash-newline would reach node and break the script.
	@node -e 'const v = process.versions.node.split(".").map(Number), m = "$(NODE_MIN)".split(".").map(Number); process.exit((v.map((x, i) => x - m[i]).find((d) => d !== 0) ?? 0) < 0 ? 1 : 0)' 2>/dev/null || { \
	  echo "❌ Node.js $$(node --version 2>/dev/null) is too old: version $(NODE_MIN) or later is needed (older releases have known vulnerabilities)."; \
	  if [ "$(UNAME)" = Darwin ]; then echo "   Update it: brew install node@26   (or nvm install 26)"; \
	  else echo "   Update it: nvm install 26   (or https://nodejs.org)"; fi; exit 1; }
ifeq ($(UNAME),Darwin)
	@# /usr/bin/swift exists even without the developer tools: ask xcrun instead.
	@xcrun --find swift >/dev/null 2>&1 || { \
	  echo "❌ The Xcode developer tools are missing (they build the Swift audio sidecar)."; \
	  echo "   Install them: xcode-select --install   (or Xcode from the App Store)"; \
	  echo "   then run the command again."; exit 1; }
	@sw_vers -productVersion | awk -F. '{ if ($$1 < 14 || ($$1 == 14 && $$2 < 2)) { \
	  print "❌ macOS 14.2 or later is required (system audio capture)."; \
	  print "   Update macOS: System Settings → General → Software Update."; exit 1 } }'
	@[ "$(ARCH)" = "arm64" ] || echo "⚠️  Intel Mac: untested (transcription uses the Neural Engine)"
	@command -v cmake >/dev/null || { \
	  echo "❌ CMake is missing (it builds llama.cpp, for the optional local AI that writes summaries)."; \
	  echo "   Install it: brew install cmake"; exit 1; }
else
	@missing=""; \
	  for c in pkg-config cc c++ meson ninja patch cmake; do command -v $$c >/dev/null || missing="$$missing $$c"; done; \
	  command -v curl >/dev/null || command -v wget >/dev/null || missing="$$missing curl"; \
	  for l in $(PKG_CONFIG_LIBS); do pkg-config --exists $$l 2>/dev/null || missing="$$missing $$l"; done; \
	  [ -n "$$LIBCLANG_PATH" ] || ls $(LIBCLANG_GLOBS) 2>/dev/null | grep -qE '/libclang(-[0-9.]+)?\.so' \
	    || missing="$$missing libclang-dev"; \
	  if [ -n "$$missing" ]; then \
	    echo "❌ Missing:$$missing"; \
	    echo "   Install the build packages: make deps"; \
	    echo "   (sudo apt install $(APT_PACKAGES))"; exit 1; fi
	@# The bundled WebRTC (echo cancellation) needs meson 0.63; Ubuntu 22.04 ships 0.61.
	@v=$$(meson --version); printf '0.63\n%s\n' "$$v" | sort -C -V || { \
	  echo "❌ meson $$v is too old (it builds the echo cancellation): version 0.63 or later is needed."; \
	  echo "   Install a newer one: pipx install meson   (sudo apt install pipx), then open a new terminal."; exit 1; }
	@{ [ -S "$$XDG_RUNTIME_DIR/pulse/native" ] || command -v pactl >/dev/null; } \
	  || echo "⚠️  No sound server found: Khairan needs PipeWire (with pipewire-pulse) or PulseAudio."
endif
	@echo "✅ Prerequisites present"

# Linux (Debian / Ubuntu): packages needed to build.
deps:
ifeq ($(UNAME),Darwin)
	@echo "macOS: install Xcode (or the Command Line Tools), Rust (rustup) and Node 26."
else
	sudo apt-get update
	sudo apt-get install -y $(APT_PACKAGES)
	@command -v cargo >/dev/null || echo "Also install Rust: https://rustup.rs"
	@command -v npm >/dev/null || echo "Also install Node 26: https://nodejs.org (or nvm)"
endif

app/ui/node_modules: app/ui/package.json app/ui/package-lock.json
	cd app/ui && npm ci
	@touch app/ui/node_modules

ui: app/ui/node_modules
	cd app/ui && npm run build

# Audio sidecar: Swift on macOS, Rust on Linux (crates/khairan-audio-linux) and Windows
# (crates/khairan-audio-windows, Git Bash). On Windows, sherpa-onnx's build script downloads its
# archive itself (or reads SHERPA_ONNX_ARCHIVE_DIR).
ifeq ($(UNAME),Linux)
RUST_SIDECAR := khairan-audio-linux
RUST_SIDECAR_ENV := SHERPA_ONNX_ARCHIVE_DIR=$(SHERPA_ARCHIVE_DIR)
else ifneq ($(EXE),)
RUST_SIDECAR := khairan-audio-windows
endif
ifeq ($(UNAME),Darwin)
sidecar:
	cd audio/KhairanAudio && swift build -c $(PROFILE)
	mkdir -p app/src-tauri/binaries
	cp audio/KhairanAudio/.build/$(PROFILE)/khairan-audio $(SIDECAR)
else ifneq ($(RUST_SIDECAR),)
ifeq ($(UNAME),Linux)
$(SHERPA_ARCHIVE):
	@mkdir -p $(SHERPA_ARCHIVE_DIR)
	@echo "Downloading sherpa-onnx $(SHERPA_VERSION) (transcription library)…"
	@want=$$(awk -v f="$(notdir $@)" '$$2 == f { print $$1 }' $(SHERPA_SHA256)); \
	  if [ -z "$$want" ]; then echo "No SHA-256 for $(notdir $@) in $(SHERPA_SHA256): add it (sha256sum of the release file)." >&2; exit 1; fi; \
	  url=https://github.com/k2-fsa/sherpa-onnx/releases/download/v$(SHERPA_VERSION)/$(notdir $@); \
	  if command -v curl >/dev/null; then curl -fL --retry 3 -o $@.part "$$url"; else wget -O $@.part "$$url"; fi || exit 1; \
	  got=$$(sha256sum $@.part | cut -d' ' -f1); \
	  if [ "$$got" != "$$want" ]; then rm -f $@.part; echo "$(notdir $@): SHA-256 $$got, expected $$want (file replaced upstream?): refused." >&2; exit 1; fi; \
	  mv $@.part $@

sidecar: $(SHERPA_ARCHIVE)
endif
sidecar:
	$(RUST_SIDECAR_ENV) $(PROGRAM_ENV) cargo build $(CARGO_PROFILE) -p $(RUST_SIDECAR) $(PROGRAM_TARGET) --locked
	mkdir -p app/src-tauri/binaries
	cp $(PROGRAMS)/$(RUST_SIDECAR)$(EXE) $(SIDECAR)
else
sidecar: sidecar-placeholder
endif

# Placeholders for `bundle.externalBin`, so that the app builds without the real helpers. On
# Windows they are shell scripts named `.exe`: tauri-build only copies them, but Windows refuses to
# start them (the core then reports the sidecar as not started). Run the app there with
# KHAIRAN_SIDECAR set to the fake sidecar (`khairan replay`, see `make dev`).
sidecar-placeholder:
	@mkdir -p app/src-tauri/binaries
	@if [ ! -f $(SIDECAR) ]; then \
	  printf '#!/bin/sh\necho "{\\"type\\":\\"error\\",\\"code\\":\\"model_missing\\",\\"message\\":\\"audio sidecar not built (make sidecar)\\",\\"recoverable\\":false}"\nsleep 2\n' > $(SIDECAR); \
	  chmod +x $(SIDECAR); fi
	@if [ ! -f $(LLM) ]; then \
	  printf '#!/bin/sh\necho "local AI helper not built (make llm)" >&2\nexit 1\n' > $(LLM); \
	  chmod +x $(LLM); fi

# Local AI helper, bundled with the app like the audio sidecar (no model: they are downloaded
# on demand from Settings).
llm:
	$(LLM_FLAGS) $(PROGRAM_ENV) cargo build $(CARGO_PROFILE) -p khairan-llm $(PROGRAM_TARGET) --locked
	mkdir -p app/src-tauri/binaries
	cp $(PROGRAMS)/khairan-llm-runner$(EXE) $(LLM)

cli:
	$(PROGRAM_ENV) cargo build $(CARGO_PROFILE) -p khairan-cli $(PROGRAM_TARGET) --locked

app: check-prereqs ui sidecar llm
	cd app && ui/node_modules/.bin/tauri build $(if $(filter debug,$(PROFILE)),--debug,) $(if $(filter Darwin,$(UNAME)),--bundles app,--no-bundle) -- --locked

models:
	$(SIDECAR) --prefetch-models

# Linux: a build from source next to the khairan package (.deb), or Sténo's former steno package,
# would leave two apps in the applications menu (another desktop-file id), and ~/.local/bin/khairan
# would come before the packaged /usr/bin/khairan in PATH. scripts/install.sh removes a build from
# source after installing the package; this is the other direction. FORCE=1 installs anyway.
check-no-package:
ifneq ($(UNAME),Darwin)
	@if [ -z "$(FORCE)" ]; then for P in khairan steno; do \
	  if dpkg-query -W -f='$${Status}' $$P 2>/dev/null | grep -q 'install ok installed'; then \
	  echo "❌ The $$P package (.deb) is installed: make install would add a second Khairan to the"; \
	  echo "   applications menu, and $(BIN_DIR)/khairan would hide the packaged CLI."; \
	  echo "   Remove the package first: sudo apt remove $$P   (your data is kept)"; \
	  echo "   or keep using it. To install the build from source anyway: make install FORCE=1"; exit 1; fi; done; fi
endif

# check-no-package first: it stops before the build, which takes minutes.
install: check-no-package app cli models
ifeq ($(UNAME),Darwin)
	mkdir -p $(APP_DIR)
	rm -rf "$(APP_DIR)/Khairan.app"
	cp -R target/release/bundle/macos/Khairan.app "$(APP_DIR)/"
	# The CLI inside the app too, as in the .dmg (signed with the app below): the app finds it
	# next to itself, and ~/.local/bin/khairan, made below, is a link to it.
	cp target/release/khairan "$(APP_DIR)/Khairan.app/Contents/MacOS/khairan"
	# Sign with the local "Khairan Local Signing" identity (created once in the keychain,
	# see scripts/local-signing.sh): the app keeps the same identity across versions and
	# macOS keeps its permissions. Otherwise, ad hoc signing. The sidecar is signed with the app.
	# The script's messages (key access prompt, replaced identity) are shown.
	# Hardened runtime: another program cannot load its code into Sténo and use its permissions.
	@ID=$$(scripts/local-signing.sh) || ID=-; \
	  codesign --force --deep $(CODESIGN_HARDENED) --sign "$$ID" "$(APP_DIR)/Khairan.app" 2>/dev/null \
	    || { ID=-; codesign --force --deep $(CODESIGN_HARDENED) --sign - "$(APP_DIR)/Khairan.app"; }; \
	  if [ "$$ID" = "-" ]; then echo "Ad hoc signature (macOS will ask for permissions again after each update)."; \
	  else echo "Signed with $$ID: permissions are kept across versions."; fi
	# Sténo 1.x's app, which Khairan.app replaces: removed only when its bundle identifier is
	# Sténo's and it is not running (never quit: it may be recording). Otherwise the 1.x updater
	# keeps restarting it, and it still opens .steno files.
	@sh scripts/remove-steno-app.sh "$(APP_DIR)"
else
	# Linux: install into the user's home directory (no sudo). The app is launched from the
	# "Sténo" desktop entry; the sidecar sits next to it (the app looks for it there).
	mkdir -p $(LIB_DIR) $(BIN_DIR) $(DATA_DIR)/applications $(DATA_DIR)/mime/packages
	# A build from source made before the rename (Sténo 1.x): its files go, or the applications
	# menu would show two entries.
	rm -rf "$(HOME)/.local/lib/steno"
	rm -f "$(BIN_DIR)/steno-app" "$(DATA_DIR)/applications/steno.desktop" "$(DATA_DIR)/mime/packages/steno.xml"
	for s in 32 128 256; do rm -f "$(DATA_DIR)/icons/hicolor/$${s}x$${s}/apps/steno.png"; done
	install -m 755 target/release/khairan-app $(LIB_DIR)/khairan-app
	install -m 755 $(SIDECAR) $(LIB_DIR)/khairan-audio
	install -m 755 $(LLM) $(LIB_DIR)/khairan-llm
	ln -sf $(LIB_DIR)/khairan-app $(BIN_DIR)/khairan-app
	# Sténo 1.x's name, for the desktop shortcuts written with it.
	ln -sf khairan-app $(BIN_DIR)/steno-app
	for s in 32 128 256; do mkdir -p $(DATA_DIR)/icons/hicolor/$${s}x$${s}/apps; done
	install -m 644 app/src-tauri/icons/32x32.png $(DATA_DIR)/icons/hicolor/32x32/apps/khairan.png
	install -m 644 app/src-tauri/icons/128x128.png $(DATA_DIR)/icons/hicolor/128x128/apps/khairan.png
	install -m 644 app/src-tauri/icons/128x128@2x.png $(DATA_DIR)/icons/hicolor/256x256/apps/khairan.png
	sed -e 's|@EXEC@|$(LIB_DIR)/khairan-app|g' packaging/linux/khairan.desktop > $(DATA_DIR)/applications/khairan.desktop
	# `.khairan` and `.steno` files (shared meetings): their MIME types, so that a double-click
	# opens Khairan.
	install -m 644 packaging/linux/khairan-mime.xml $(DATA_DIR)/mime/packages/khairan.xml
	-command -v update-mime-database >/dev/null && update-mime-database $(DATA_DIR)/mime
	-command -v update-desktop-database >/dev/null && update-desktop-database -q $(DATA_DIR)/applications
	-command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t $(DATA_DIR)/icons/hicolor
endif
	mkdir -p $(BIN_DIR)
ifeq ($(UNAME),Darwin)
	# The CLI inside the app: an update of the app by the .dmg or Homebrew is then the command's too.
	ln -sfn "$$(cd "$(APP_DIR)" && pwd)/Khairan.app/Contents/MacOS/khairan" "$(BIN_DIR)/khairan"
else
	cp target/release/khairan $(BIN_DIR)/khairan
endif
	# Sténo 1.x's name: agents whose MCP server was declared as `steno mcp` keep working.
	ln -sf khairan $(BIN_DIR)/steno
	@echo ""
	@echo "✅ Installed. CLI: $(BIN_DIR)/khairan (add this directory to your PATH if needed)."
ifeq ($(UNAME),Darwin)
	@echo "   Launch Khairan from $(APP_DIR), then check with: khairan doctor"
else
	@echo "   Launch Khairan from your applications (or $(BIN_DIR)/khairan-app), then: khairan doctor"
endif

# Removes what `make install` installed, after the skill and MCP server `khairan skill install`
# added to the agents. Your data, models and logs stay: docs/guide/installation.md, "Uninstalling",
# says where they are. Quit Khairan first, and untick Settings → Profile → At login.
uninstall:
	-@[ -x "$(BIN_DIR)/khairan" ] && "$(BIN_DIR)/khairan" skill uninstall || ([ -x "$(BIN_DIR)/steno" ] && "$(BIN_DIR)/steno" skill uninstall)
ifeq ($(UNAME),Darwin)
	rm -rf "$(APP_DIR)/Khairan.app"
	rm -f "$(BIN_DIR)/khairan" "$(BIN_DIR)/steno"
else
	rm -f "$(LIB_DIR)/khairan-app" "$(LIB_DIR)/khairan-audio" "$(LIB_DIR)/khairan-llm"
	-rmdir "$(LIB_DIR)" 2>/dev/null
	rm -f "$(BIN_DIR)/khairan" "$(BIN_DIR)/steno" "$(BIN_DIR)/khairan-app" "$(DATA_DIR)/applications/khairan.desktop" "$(DATA_DIR)/mime/packages/khairan.xml"
	for s in 32 128 256; do rm -f "$(DATA_DIR)/icons/hicolor/$${s}x$${s}/apps/khairan.png"; done
	# What a build from source made before the rename (Sténo 1.x) left.
	rm -rf "$(HOME)/.local/lib/steno"
	rm -f "$(BIN_DIR)/steno-app" "$(DATA_DIR)/applications/steno.desktop" "$(DATA_DIR)/mime/packages/steno.xml"
	for s in 32 128 256; do rm -f "$(DATA_DIR)/icons/hicolor/$${s}x$${s}/apps/steno.png"; done
	-command -v update-mime-database >/dev/null && update-mime-database $(DATA_DIR)/mime
	-command -v update-desktop-database >/dev/null && update-desktop-database -q $(DATA_DIR)/applications
	-command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t $(DATA_DIR)/icons/hicolor
endif
	@echo "✅ Khairan removed. Your data is kept: see docs/guide/installation.md, \"Uninstalling\", to erase it too."

# Linux: Debian / Ubuntu package (app, sidecar, local AI helper, CLI, desktop entry). The audio
# models are downloaded by scripts/install.sh after the package (`khairan-audio --prefetch-models`),
# otherwise at the first meeting, which says so (docs/contracts.md §2, `model_missing`); local AI
# models only when the user asks for one in Settings.
deb: check-prereqs ui sidecar llm cli
	cd app && ui/node_modules/.bin/tauri build --bundles deb -- --locked
	@ls -1 target/release/bundle/deb/*.deb

test: test-rust test-swift test-ui test-e2e

# Swift: audio sidecar (protocol, filters, retranscription), macOS only.
test-swift:
ifeq ($(UNAME),Darwin)
	cd audio/KhairanAudio && swift test
else
	@echo "(Swift tests: macOS only)"
endif

# macOS: the echo cancellation of the Linux and Windows sidecars (Rust, crates/khairan-aec), linked into the Swift one.
# Always the release profile: ten times slower without optimizations. The library is made one object that shows its own
# functions only (those of KhairanAEC.h) and Rust's exception routine, as a weak definition: FluidAudio brings a Rust library
# too, the linker refuses two such routines under one name, and macOS takes three at most in a program (C++, Objective-C and
# one more) under different ones (#1658). SwiftPM does not follow this library: when it changed, touching the target that
# links it links the sidecar again.
AEC_LIB := audio/KhairanAudio/lib/libkhairan_aec.a
AEC_OBJECT := target/release/khairan_aec_alone.o
AEC_FUNCTIONS := new free render capture waiting
ifeq ($(UNAME),Darwin)
sidecar test-swift: echo-canceller
endif
echo-canceller:
	cargo build --release -p khairan-aec --locked
	@mkdir -p $(dir $(AEC_LIB))
	xcrun clang -r -nostdlib -mmacosx-version-min=14.2 $(foreach f,$(AEC_FUNCTIONS),-Wl,-u,_khairan_aec_$(f)) \
	  -Wl,-exported_symbol,'_khairan_aec_*' -Wl,-exported_symbol,_rust_eh_personality \
	  -o $(AEC_OBJECT) target/release/libkhairan_aec.a
	python3 scripts/weaken-symbol.py $(AEC_OBJECT) _rust_eh_personality
	xcrun libtool -static -D -o $(AEC_OBJECT:.o=.a) $(AEC_OBJECT)
	@cmp -s $(AEC_OBJECT:.o=.a) $(AEC_LIB) || { \
	  cp $(AEC_OBJECT:.o=.a) $(AEC_LIB) && touch audio/KhairanAudio/Sources/KhairanAEC/KhairanAEC.c; }

# Package.swift accepts a range of FluidAudio versions and Package.resolved pins the exact one:
# fail when they disagree instead of letting SwiftPM resolve again and build whatever tag is
# newest that day (#254). After a deliberate dependency change, run
# `cd audio/KhairanAudio && swift package resolve` and commit Package.resolved.
ifeq ($(UNAME),Darwin)
sidecar test-swift: swift-resolved
endif
swift-resolved:
	cd audio/KhairanAudio && swift package --force-resolved-versions resolve

# Rust: unit, functional (CLI as a subprocess), acceptance (fake agent), perf.
test-rust: sidecar-placeholder ui $(if $(filter Linux,$(UNAME)),$(SHERPA_ARCHIVE))
	SHERPA_ONNX_ARCHIVE_DIR=$(SHERPA_ARCHIVE_DIR) cargo test --workspace
	cargo test -p khairan-mobile --features demo
	cargo test -p khairan-core --release --test perf -- --ignored --test-threads=1

# The UI is built once (`ui`) however many of these targets one `make` runs.
test-ui: ui
	cd app/ui && npm run check && npm run test:unit

# Playwright e2e: mock + real (UI → khairan serve → core → fake agent → SQLite).
# On a fresh Mac: run `cd app/ui && npx playwright install chromium` once.
# Playwright is called directly, as in CI: `npm run test:e2e` would build the UI and the CLI again.
test-e2e: ui
	cargo build -p khairan-cli
	cd app/ui && npm run build:mobile && npm run build:demo && npx playwright test --project=maquette --project=reel --project=mobile --project=demo

# UI + real core in a browser (simulated sidecar, fake agent):
# open the address it prints: http://127.0.0.1:4180/?backend=http&token=…
serve: ui
	cargo build -p khairan-cli
	PATH="$(CURDIR)/fixtures/fake-bin:$(CURDIR)/target/debug:$$PATH" \
	  KHAIRAN_HOME="$${KHAIRAN_HOME:-$(CURDIR)/.dev-home}" \
	  KHAIRAN_SIDECAR="$(CURDIR)/target/debug/khairan replay $(CURDIR)/fixtures/daily-45min.jsonl --speed 20" \
	  target/debug/khairan serve --port 4180 --ui app/ui/dist

# Development: UI served by Vite, sidecar simulated with the sample daily, fake agent.
dev: app/ui/node_modules sidecar-placeholder
	cargo build -p khairan-cli
	cd app && PATH="$(CURDIR)/fixtures/fake-bin:$(CURDIR)/target/debug:$$PATH" \
	  KHAIRAN_HOME="$${KHAIRAN_HOME:-$(CURDIR)/.dev-home}" \
	  KHAIRAN_SIDECAR="$(CURDIR)/target/debug/khairan replay $(CURDIR)/fixtures/daily-45min.jsonl --speed 20" \
	  ui/node_modules/.bin/tauri dev

simulate:
	cargo build -p khairan-cli
	PATH="$(CURDIR)/fixtures/fake-bin:$$PATH" KHAIRAN_HOME="$${KHAIRAN_HOME:-$(CURDIR)/.dev-home}" \
	  target/debug/khairan simulate fixtures/daily-45min.jsonl

fixtures:
	python3 fixtures/generate.py

mcp-config:
	@echo "To give an agent access to your meetings (read-only):"
	@echo "  claude mcp add khairan -- $(BIN_DIR)/khairan mcp"
	@echo "  codex mcp add khairan -- $(BIN_DIR)/khairan mcp"

clean:
	cargo clean
	rm -rf app/ui/dist app/ui/node_modules audio/KhairanAudio/.build .dev-home
