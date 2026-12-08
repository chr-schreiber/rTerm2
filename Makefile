# rterm2 – Bauen und Installieren
#
#   make                 Release-Build (target/release/rterm2 und target/release/mdv)
#   make install         nach ~/.local installieren (rterm2, mdv, Startmenü-Eintrag)
#   make config          Config-Vorlage nach ~/.config/rterm2/config.toml (überschreibt nichts)
#   make uninstall       wieder entfernen
#   make deb             Debian-Paket (target/debian/*.deb, braucht cargo-deb)
#   make bundle          macOS: App-Bündel target/rTerm2.app
#   make install-app     macOS: rTerm2.app nach ~/Applications
#   make tag V=0.3.2     neue Version: Cargo.toml + Cargo.lock, Commit, Tag v0.3.2
#   make release V=0.3.2 wie tag, danach pushen (GitHub baut Pakete und Release)
#
# Systemweit:            sudo make install PREFIX=/usr/local
# Für Pakete:            make install DESTDIR=/tmp/pkg PREFIX=/usr

PREFIX  ?= $(HOME)/.local
BINDIR  ?= $(PREFIX)/bin
APPDIR  ?= $(PREFIX)/share/applications
DOCDIR  ?= $(PREFIX)/share/doc/rterm2
DESTDIR ?=

CARGO   ?= cargo
BIN     ?= target/release/rterm2
MDV     ?= target/release/mdv
VERSION := $(shell sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
APP     := target/rTerm2.app
APPDIR_MAC ?= $(HOME)/Applications
CONFIG_DIR := $(or $(XDG_CONFIG_HOME),$(HOME)/.config)/rterm2

.PHONY: all build debug run test check fmt clippy install uninstall config deb app bundle install-app tag release clean help

all: build

## build      Release-Build (rterm2 + Markdown-Viewer mdv)
build:
	$(CARGO) build --release --workspace

## debug      Debug-Build
debug:
	$(CARGO) build --workspace

## run        Release-Build starten, mit Log-Ausgabe
run:
	RUST_LOG=rterm2=info $(CARGO) run --release --bin rterm2

## test       Unit-Tests
test:
	$(CARGO) test --workspace

## check      Kompilieren ohne Binary (schnell)
check:
	$(CARGO) check --workspace

## fmt        Code formatieren
fmt:
	$(CARGO) fmt

## clippy     Lint
clippy:
	$(CARGO) clippy --release --workspace --all-targets -- -D warnings

## install    Programm, Markdown-Viewer mdv, Startmenü-Eintrag und Doku installieren
install: build
	install -Dm755 $(BIN) "$(DESTDIR)$(BINDIR)/rterm2"
	install -Dm755 $(MDV) "$(DESTDIR)$(BINDIR)/mdv"
	install -Dm644 rterm2.desktop "$(DESTDIR)$(APPDIR)/rterm2.desktop"
	install -Dm644 README.md README.de.md config.example.toml -t "$(DESTDIR)$(DOCDIR)"
	@if [ -z "$(DESTDIR)" ] && command -v update-desktop-database >/dev/null 2>&1; then \
		update-desktop-database "$(APPDIR)" >/dev/null 2>&1 || true; \
	fi
	@echo "rterm2 und mdv installiert nach $(DESTDIR)$(BINDIR)/"
	@case ":$$PATH:" in *":$(BINDIR):"*) ;; *) \
		[ -n "$(DESTDIR)" ] || echo "Hinweis: $(BINDIR) steht nicht in PATH – das Startmenü findet rterm2 dann nicht." ;; \
	esac

## uninstall  Installierte Dateien entfernen (die eigene Config bleibt)
uninstall:
	rm -f "$(DESTDIR)$(BINDIR)/rterm2" "$(DESTDIR)$(BINDIR)/mdv"
	rm -f "$(DESTDIR)$(APPDIR)/rterm2.desktop"
	rm -rf "$(DESTDIR)$(DOCDIR)"

## config     config.example.toml als eigene Config anlegen (nur wenn noch keine da ist)
config:
	@if [ -e "$(CONFIG_DIR)/config.toml" ]; then \
		echo "$(CONFIG_DIR)/config.toml gibt es schon – nicht überschrieben."; \
		echo "Vorlage zum Vergleichen: config.example.toml"; \
	else \
		install -Dm644 config.example.toml "$(CONFIG_DIR)/config.toml"; \
		echo "Config angelegt: $(CONFIG_DIR)/config.toml"; \
	fi

## deb        Debian-Paket bauen (braucht: cargo install cargo-deb) → target/debian/
deb: build
	$(CARGO) deb --no-build

## bundle     macOS: App-Bündel target/rTerm2.app bauen
bundle: build app

## app        macOS: vorhandene Binaries als rTerm2.app verpacken (BIN=…, MDV=…)
app:
	rm -rf "$(APP)"
	install -d "$(APP)/Contents/MacOS" "$(APP)/Contents/Resources"
	install -m755 "$(BIN)" "$(APP)/Contents/MacOS/rterm2"
	install -m755 "$(MDV)" "$(APP)/Contents/MacOS/mdv"
	sed 's/@VERSION@/$(VERSION)/g' macos/Info.plist.in > "$(APP)/Contents/Info.plist"
	install -m644 config.example.toml README.md README.de.md "$(APP)/Contents/Resources/"
	@if command -v codesign >/dev/null 2>&1; then \
		codesign --force --deep --sign - "$(APP)" && echo "ad-hoc signiert"; \
	fi
	@echo "App-Bündel: $(APP) (Version $(VERSION))"

## install-app macOS: rTerm2.app nach ~/Applications kopieren
install-app: bundle
	install -d "$(APPDIR_MAC)"
	rm -rf "$(APPDIR_MAC)/rTerm2.app"
	cp -R "$(APP)" "$(APPDIR_MAC)/"
	@echo "Installiert: $(APPDIR_MAC)/rTerm2.app"

## tag        Neue Version anlegen: make tag V=0.3.2 (Cargo.toml, mdv/Cargo.toml, Cargo.lock, Commit, Tag v0.3.2)
tag:
	@[ -n "$(V)" ] || { echo "Version fehlt: make tag V=X.Y.Z  (aktuell: $(VERSION))"; exit 1; }
	@echo "$(V)" | grep -Eq '^[0-9]+\.[0-9]+\.[0-9]+$$' || { echo "Version \"$(V)\": bitte im Format X.Y.Z"; exit 1; }
	@[ "$(V)" != "$(VERSION)" ] || { echo "Cargo.toml steht schon auf $(V)."; exit 1; }
	@git diff --quiet && git diff --cached --quiet || { echo "Es gibt nicht committete Änderungen – erst committen oder stashen."; exit 1; }
	@! git rev-parse -q --verify "refs/tags/v$(V)" >/dev/null || { echo "Tag v$(V) gibt es schon."; exit 1; }
	@[ "$$(git rev-parse --abbrev-ref HEAD)" = main ] || echo "Hinweis: du bist nicht auf main, sondern auf $$(git rev-parse --abbrev-ref HEAD)."
	for f in Cargo.toml mdv/Cargo.toml; do sed -i.bak 's/^version = ".*"/version = "$(V)"/' $$f && rm $$f.bak || exit 1; done
	$(CARGO) update -p rterm2 -p mdv --offline
	git add Cargo.toml mdv/Cargo.toml Cargo.lock
	git commit -m "Version $(V)"
	git tag -a "v$(V)" -m "rTerm2 $(V)"
	@echo "Version $(V) angelegt (Tag v$(V)). Hochladen: git push && git push origin v$(V)  – oder gleich: make release V=$(V)"

## release    Wie tag, dann Commit und Tag pushen: GitHub baut die Pakete und das Release
release: tag
	git push
	git push origin "v$(V)"

## clean      Build-Verzeichnis löschen
clean:
	$(CARGO) clean

## help       diese Übersicht
help:
	@grep -E '^## ' $(MAKEFILE_LIST) | sed 's/^## /  make /'
