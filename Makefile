APP_NAME := cosmic-ext-cast-applet
APP_ID := com.gpkvt.CosmicCastApplet
PREFIX ?= /usr/local
BINDIR ?= $(PREFIX)/bin
DATADIR ?= $(if $(filter /usr/local,$(PREFIX)),/usr/share,$(PREFIX)/share)
DESTDIR ?=

.PHONY: build check install install-files uninstall
build:
	cargo build --release --locked

check:
	cargo fmt --check
	cargo test --locked
	cargo check --locked

install: build
	$(MAKE) install-files

install-files:
	install -Dm0755 target/release/$(APP_NAME) "$(DESTDIR)$(BINDIR)/$(APP_NAME)"
	install -Dm0644 data/$(APP_ID).desktop "$(DESTDIR)$(DATADIR)/applications/$(APP_ID).desktop"
	sed 's|@BINDIR@|$(BINDIR)|g' data/$(APP_ID).Plugin1.service | \
	    install -Dm0644 /dev/stdin "$(DESTDIR)$(DATADIR)/dbus-1/services/$(APP_ID).Plugin1.service"

uninstall:
	rm -f "$(DESTDIR)$(BINDIR)/$(APP_NAME)" "$(DESTDIR)$(DATADIR)/applications/$(APP_ID).desktop" "$(DESTDIR)$(DATADIR)/dbus-1/services/$(APP_ID).Plugin1.service"
