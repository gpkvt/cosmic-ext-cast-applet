APP_NAME := cosmic-ext-cast-applet
APP_ID := com.gpkvt.CosmicCastApplet
PREFIX ?= /usr/local
BINDIR ?= $(PREFIX)/bin
DATADIR ?= $(if $(filter /usr/local,$(PREFIX)),/usr/share,$(PREFIX)/share)
DESTDIR ?=
USER_PREFIX ?= $(HOME)/.local
USER_DATADIR ?= $(if $(XDG_DATA_HOME),$(XDG_DATA_HOME),$(USER_PREFIX)/share)
UPDATE_REMOTE ?= origin
UPDATE_BRANCH ?= main

.PHONY: build check install install-files install-user update restart-user uninstall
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

install-user: build
	$(MAKE) install-files PREFIX="$(USER_PREFIX)" BINDIR="$(USER_PREFIX)/bin" DATADIR="$(USER_DATADIR)"

update:
	git pull --ff-only "$(UPDATE_REMOTE)" "$(UPDATE_BRANCH)"
	$(MAKE) install-user
	$(MAKE) restart-user

restart-user:
	pkill -TERM -u "$$(id -u)" -f '(^|/)$(APP_NAME) --plugin-service$$' || test "$$?" -eq 1
	pkill -TERM -u "$$(id -u)" -x cosmic-panel || test "$$?" -eq 1

uninstall:
	rm -f "$(DESTDIR)$(BINDIR)/$(APP_NAME)" "$(DESTDIR)$(DATADIR)/applications/$(APP_ID).desktop" "$(DESTDIR)$(DATADIR)/dbus-1/services/$(APP_ID).Plugin1.service"
