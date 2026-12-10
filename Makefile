APP_NAME := cosmic-ext-cast-applet
APP_ID := com.gpkvt.CosmicCastApplet
PREFIX ?= /usr/local
BINDIR ?= $(PREFIX)/bin
DATADIR ?= $(if $(filter /usr/local,$(PREFIX)),/usr/share,$(PREFIX)/share)
DESTDIR ?=

.PHONY: build check install uninstall
build:
	cargo build --release --locked

check:
	cargo fmt --check
	cargo test --locked
	cargo check --locked

install: build
	install -Dm0755 target/release/$(APP_NAME) "$(DESTDIR)$(BINDIR)/$(APP_NAME)"
	install -Dm0644 data/$(APP_ID).desktop "$(DESTDIR)$(DATADIR)/applications/$(APP_ID).desktop"

uninstall:
	rm -f "$(DESTDIR)$(BINDIR)/$(APP_NAME)" "$(DESTDIR)$(DATADIR)/applications/$(APP_ID).desktop"
