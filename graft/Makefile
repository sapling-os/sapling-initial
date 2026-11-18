BIN_NAME    := graft
RUST_DIR    := graft
SCRIPTS_DIR := scripts
SANDBOX     := $(SCRIPTS_DIR)/graft_sandbox
MANIFEST    := $(RUST_DIR)/Cargo.toml

PROFILE     ?= release
TARGET      ?=
PACKAGES    ?=
SB_ARGS     ?=

PREFIX      ?= /usr/local/
BIN_DIR     ?= $(PREFIX)/bin

ifeq ($(filter debug dev,$(PROFILE)),)
    CARGO_PROFILE_FLAG := --release
    PROFILE_DIR        := release
else
    CARGO_PROFILE_FLAG := 
    PROFILE_DIR        := debug
endif

ifdef TARGET
    CARGO_TARGET_FLAG  := --target $(TARGET)
    BIN_PATH           := $(RUST_DIR)/target/$(TARGET)/$(PROFILE_DIR)/$(BIN_NAME)
else
    CARGO_TARGET_FLAG  :=
    BIN_PATH           := $(RUST_DIR)/target/$(PROFILE_DIR)/$(BIN_NAME)
    export RUSTFLAGS   ?= -C target-feature=+crt-static
endif

.DEFAULT_GOAL := build
.PHONY: build test sandbox install clean help

build:
	@cargo build --manifest-path $(MANIFEST) $(CARGO_PROFILE_FLAG) $(CARGO_TARGET_FLAG)

test: build
	@cargo test --manifest-path $(MANIFEST) $(CARGO_TARGET_FLAG) -- --no-capture
	@chmod +x $(SANDBOX)
	@$(SANDBOX) -c "$(BIN_NAME) --help" $(BIN_PATH)

sandbox: build
	@chmod +x $(SANDBOX)
	@$(SANDBOX) $(SB_ARGS) $(BIN_PATH) $(PACKAGES)

install: build
	install -Dm755 $(BIN_PATH) $(DESTDIR)$(BINDIR)/$(BIN_NAME)

clean:
	@cargo clean --manifest-path $(MANIFEST)

help:
	@printf "Targets:\n"
	@printf "  make [build]   Build statically linked $(BIN_NAME) ($(PROFILE))\n"
	@printf "  make test      Run Cargo tests and verify binary execution in sandbox\n"
	@printf "  make sandbox   Build and enter interactive sandbox\n"
	@printf "  make install   Install $(BIN_NAME) to $(DESTDIR)$(BINDIR)\n"
	@printf "  make clean     Remove Cargo build artifacts\n"
	@printf "\nVariables:\n"
	@printf "  PROFILE=debug|release             (default: release)\n"
	@printf "  TARGET=x86_64-unknown-linux-musl  (optional explicit Rust target)\n"
	@printf "  PACKAGES=/path/to/pkgs            (mounted at /repo in sandbox)\n"
	@printf "  SB_ARGS='--keep --net'            (extra flags for graft_sb)\n"
	@printf "  DESTDIR=/mnt/lfs PREFIX=/usr      (staged install paths)\n"
