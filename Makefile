.PHONY: build install app check lint test fmt tools
.PHONY: cli-fmt cli-fmt-check cli-lint cli-test app-fmt app-fmt-check app-lint app-analyze app-dupes app-dupes-report

# Rust comes from rustup, which reads rust-toolchain.toml. Homebrew keeps rustup out of PATH because
# it conflicts with its own rust, so its directory is put first here.
RUSTUP_BIN := $(firstword $(wildcard /opt/homebrew/opt/rustup/bin $(HOME)/.cargo/bin))
RUST_ENV := PATH="$(RUSTUP_BIN):$$PATH"
CARGO := $(RUST_ENV) cargo

TOOLS := bin/tools

# Release binaries pinned by version and SHA-256; cargo tools pinned by version and built --locked.
SWIFTLINT_VERSION := 0.65.1
SWIFTLINT_SHA256 := c1e429b0599cf1b516f369a2d9ec04eaf0e436f3c12b637df8851fa52ff694d0
SWIFTLINT := $(TOOLS)/swiftlint-$(SWIFTLINT_VERSION)

JSCPD_VERSION := 5.4.3
JSCPD_SHA256 := e119c4c5388118ad348a799c478589f7ad0fa707c0b7c819d6febc94f6f98522
JSCPD := $(TOOLS)/jscpd-$(JSCPD_VERSION)

CARGO_MODERNIZE_VERSION := 0.3.6
CARGO_MACHETE_VERSION := 0.10.1
CARGO_DENY_VERSION := 0.22.3
CARGO_MODERNIZE := $(TOOLS)/cargo-modernize-$(CARGO_MODERNIZE_VERSION)/bin/cargo-modernize
CARGO_MACHETE := $(TOOLS)/cargo-machete-$(CARGO_MACHETE_VERSION)/bin/cargo-machete
CARGO_DENY := $(TOOLS)/cargo-deny-$(CARGO_DENY_VERSION)/bin/cargo-deny

APP_SWIFT = $(shell find app/Sources -name '*.swift')

build:
	./build.sh

install:
	./build.sh --install --run

check: lint test

lint: cli-lint app-lint app-analyze app-dupes

test: cli-test

fmt: cli-fmt app-fmt

tools: $(SWIFTLINT) $(JSCPD) $(CARGO_MODERNIZE) $(CARGO_MACHETE) $(CARGO_DENY)

$(SWIFTLINT):
	scripts/fetch-tool.sh \
		https://github.com/realm/SwiftLint/releases/download/$(SWIFTLINT_VERSION)/portable_swiftlint.zip \
		$(SWIFTLINT_SHA256) swiftlint $@

$(JSCPD):
	scripts/fetch-tool.sh \
		https://github.com/kucherenko/jscpd/releases/download/v$(JSCPD_VERSION)/jscpd-darwin-arm64.tar.gz \
		$(JSCPD_SHA256) jscpd $@

$(CARGO_MODERNIZE):
	$(CARGO) install cargo-modernize@$(CARGO_MODERNIZE_VERSION) --locked --root $(TOOLS)/cargo-modernize-$(CARGO_MODERNIZE_VERSION)

$(CARGO_MACHETE):
	$(CARGO) install cargo-machete@$(CARGO_MACHETE_VERSION) --locked --root $(TOOLS)/cargo-machete-$(CARGO_MACHETE_VERSION)

$(CARGO_DENY):
	$(CARGO) install cargo-deny@$(CARGO_DENY_VERSION) --locked --root $(TOOLS)/cargo-deny-$(CARGO_DENY_VERSION)

# --- CLI (Rust) -------------------------------------------------------------------------------------

cli-fmt:
	$(CARGO) fmt --all

cli-fmt-check:
	$(CARGO) fmt --all --check

# cargo-modernize names what a newer Rust says shorter; cargo-machete a dependency nothing uses;
# cargo-deny a license the app may not ship, a crate from an unknown source and a crate built twice.
cli-lint: cli-fmt-check $(CARGO_MODERNIZE) $(CARGO_MACHETE) $(CARGO_DENY) $(JSCPD)
	$(CARGO) clippy --locked --all-targets -- -D warnings
	$(RUST_ENV) $(CARGO_MODERNIZE) modernize --check
	$(RUST_ENV) $(CARGO_MACHETE)
	$(RUST_ENV) $(CARGO_DENY) deny check -D warnings bans licenses sources
	$(JSCPD) --config .jscpd.json src

cli-test:
	$(CARGO) test --locked

# --- App (Swift) ------------------------------------------------------------------------------------
# swift-format is the one bundled with Xcode; SwiftLint owns meaning, swift-format owns layout.

app-fmt:
	xcrun swift-format format -i --parallel --configuration app/.swift-format $(APP_SWIFT)

app-fmt-check:
	xcrun swift-format lint --strict --parallel --configuration app/.swift-format $(APP_SWIFT)

app-lint: app-fmt-check $(SWIFTLINT)
	cd app && ../$(SWIFTLINT) lint --quiet

# Dead code and unused imports, which take the compiler's index: SwiftLint reads the log of a clean
# build, made apart from app/.build so as not to throw that one away.
APP_ANALYZE := $(CURDIR)/bin/analyze
app-analyze: $(SWIFTLINT)
	mkdir -p $(APP_ANALYZE)
	cd app && swift package --scratch-path $(APP_ANALYZE)/build clean
	cd app && swift build -v --scratch-path $(APP_ANALYZE)/build > $(APP_ANALYZE)/build.log 2>&1 || \
		{ tail -40 $(APP_ANALYZE)/build.log; exit 1; }
	cd app && ../$(SWIFTLINT) analyze --quiet --compiler-log-path $(APP_ANALYZE)/build.log

# Two passes, both fatal: exact copies and structurally similar functions, then copies whose names
# were changed.
app-dupes: $(JSCPD)
	cd app && ../$(JSCPD) --config .jscpd.json .
	cd app && ../$(JSCPD) --config .jscpd.json --ignore-identifiers=consistent --min-tokens 100 .

# Copies with renamed identifiers and literals: noisy with AppKit layout code, read by hand, never fails.
app-dupes-report: $(JSCPD)
	cd app && ../$(JSCPD) --config .jscpd.json --ignore-identifiers --ignore-literals --min-tokens 100 . || true
