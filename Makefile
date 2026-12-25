# Toss - build, test and run. `make help` lists the targets.

FRB_CODEGEN ?= flutter_rust_bridge_codegen

.DEFAULT_GOAL := help
.PHONY: help setup ci fmt fmt-check lint test test-rust test-flutter test-app audit \
        generate-ffi generate-l10n generate-icons prepare run run-relay build-macos build-windows build-linux \
        build-android build-ios docker clean

help: ## List all targets
	@grep -E '^[a-z-]+:.*## ' $(MAKEFILE_LIST) | awk -F ':.*## ' '{printf "  %-15s %s\n", $$1, $$2}'

setup: ## Check the toolchain and fetch dependencies
	@./scripts/setup.sh

ci: fmt-check lint test ## Everything CI checks. Run before each commit

# Lets macOS builds work on ExFAT drives. Does nothing elsewhere.
prepare:
	@./scripts/prepare-build-dir.sh

fmt: ## Format all code
	cargo fmt --all
	cd flutter_app && dart format lib test

fmt-check:
	cargo fmt --all --check
	cd flutter_app && dart format --output=none --set-exit-if-changed lib test

lint: ## Clippy and Flutter analyzer
	cargo clippy --workspace --all-targets -- -D warnings
	cd flutter_app && flutter analyze

test: test-rust test-flutter ## All tests

test-rust: ## Core, relay and end-to-end sync tests
	cargo test --workspace

test-flutter: prepare ## Widget tests
	cd flutter_app && flutter test test/*_test.dart

test-app: prepare ## Pair the real app on this machine with a second device
	./scripts/test-app.sh

audit: ## Check dependencies for known vulnerabilities (needs cargo-audit)
	cargo audit

# Install the generator with:
# cargo install flutter_rust_bridge_codegen --version 2.13.0
generate-ffi: ## Regenerate the bridge after changing flutter_app/rust/src/api
	cd flutter_app && $(FRB_CODEGEN) generate

generate-l10n: ## Regenerate the texts after changing app_en.arb
	./scripts/generate-l10n.sh

generate-icons: ## Regenerate all icons after changing branding/*.svg
	npm --prefix docs ci
	node branding/generate-icons.mjs

run: prepare ## Run the app on this machine
	cd flutter_app && flutter run

run-relay: ## Run a relay on port 8080
	cargo run --package toss_relay

build-macos build-windows build-linux build-ios: build-%: prepare ## Release build for one platform
	cd flutter_app && flutter build $* --release

build-android: prepare ## Release APK
	cd flutter_app && flutter build apk --release

docker: ## Build the relay image
	docker build --file relay_server/Dockerfile --tag toss-relay .

clean: ## Remove build output
	cargo clean
	cd flutter_app && flutter clean
