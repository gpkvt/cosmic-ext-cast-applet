APP_NAME := cosmic-ext-cast-applet
APP_ID := com.gpkvt.CosmicCastApplet
PREFIX ?= /usr/local
BINDIR ?= $(PREFIX)/bin
DATADIR ?= $(if $(filter /usr/local,$(PREFIX)),/usr/share,$(PREFIX)/share)
DESTDIR ?=
USER_PREFIX ?= $(HOME)/.local
USER_DATADIR ?= $(if $(XDG_DATA_HOME),$(XDG_DATA_HOME),$(USER_PREFIX)/share)
# Set to 0 to install the checkout as it is, without pulling.
UPDATE ?= 1
UPDATE_REMOTE ?= origin
UPDATE_BRANCH ?= main
PYTHON ?= python3

.PHONY: build check install install-files install-user pull update restart-user uninstall
build:
	cargo build --release --locked

check:
	$(PYTHON) -B -m unittest discover -s tests
	cargo fmt --check
	cargo test --locked
	cargo check --locked

# Pull, build, install for the current user and restart the running applet.
# With DESTDIR, only stage the files.
install:
ifeq ($(strip $(DESTDIR)),)
	@if [ -t 1 ]; then clear || true; fi
	@if [ "$(UPDATE)" = 1 ]; then $(MAKE) pull; fi
	$(MAKE) install-user
	$(MAKE) restart-user
else
	$(MAKE) build
	$(MAKE) install-files
endif

install-files:
	install -Dm0755 target/release/$(APP_NAME) "$(DESTDIR)$(BINDIR)/$(APP_NAME)"
	sed 's|^Exec=.*|Exec="$(BINDIR)/$(APP_NAME)"|' data/$(APP_ID).desktop | \
	    install -Dm0644 /dev/stdin "$(DESTDIR)$(DATADIR)/applications/$(APP_ID).desktop"
	install -Dm0644 data/$(APP_ID)-symbolic.svg "$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/apps/$(APP_ID)-symbolic.svg"
	sed 's|@BINDIR@|$(BINDIR)|g' data/$(APP_ID).Plugin1.service | \
	    install -Dm0644 /dev/stdin "$(DESTDIR)$(DATADIR)/dbus-1/services/$(APP_ID).Plugin1.service"

install-user: build
	$(MAKE) install-files PREFIX="$(USER_PREFIX)" BINDIR="$(USER_PREFIX)/bin" DATADIR="$(USER_DATADIR)"

pull:
	git pull --ff-only "$(UPDATE_REMOTE)" "$(UPDATE_BRANCH)"

update: install

restart-user:
ifeq ($(strip $(DESTDIR)),)
	$(PYTHON) scripts/restart-applet.py "$(USER_PREFIX)/bin/$(APP_NAME)"
else
	@echo "Skipping applet restart for staged installation."
endif

uninstall:
	rm -f "$(DESTDIR)$(BINDIR)/$(APP_NAME)" \
	    "$(DESTDIR)$(DATADIR)/applications/$(APP_ID).desktop" \
	    "$(DESTDIR)$(DATADIR)/dbus-1/services/$(APP_ID).Plugin1.service" \
	    "$(DESTDIR)$(DATADIR)/icons/hicolor/scalable/apps/$(APP_ID)-symbolic.svg"
