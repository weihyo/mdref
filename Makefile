.DEFAULT_GOAL := help

CARGO ?= cargo
export CARGO

.PHONY: help build build-release check fmt fmt-check clippy doc test

help: ## List available commands
	@awk 'BEGIN { FS = ":.*## " } /^[a-zA-Z0-9_-]+:.*## / { printf "  %-14s %s\n", $$1, $$2 }' $(MAKEFILE_LIST)

build: ## Build the debug binary
	$(CARGO) build --locked

build-release: ## Build the optimized release binary
	$(CARGO) build --locked --release

check: fmt-check clippy doc ## Check formatting, lints, and documentation without modifying files

fmt: ## Format Rust sources
	$(CARGO) fmt --all

fmt-check: ## Check Rust formatting
	bash scripts/ci.sh fmt

clippy: ## Run Clippy checks
	bash scripts/ci.sh lint

doc: ## Build documentation and reject warnings
	bash scripts/ci.sh doc

test: ## Run the test suite
	bash scripts/ci.sh test
