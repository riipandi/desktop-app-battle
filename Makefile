.DEFAULT_GOAL := help

CARGO     := $(shell command -v cargo 2>/dev/null)
KEYS      := rune cpui gpui gpui-fast
APP       ?= all
APPS      := $(if $(filter all,$(APP)),$(KEYS),$(APP))
PORT      ?= 8787
SEED_DB   ?= results/tmp/seed.db
HTTP_DIR  ?= results/tmp/http
SCENARIO  ?= idle
EDITOR_DIR ?= results/tmp/editor
IMAGES_DIR ?= results/tmp/images
FILES_DIR  ?= results/tmp/files
SOAK_DURATION ?= 3600
# Release builds in parallel across apps (JOBS=1 builds one after another, output streamed).
JOBS      ?= 4
BUILD_LOG_DIR ?= results/tmp/build

# Each app is a standalone crate (see docs/workflow.md), so every cargo target loops
# over apps/<key>-bench. Select one with APP=gpui (default: all).
space := $(subst ,, )
comma := ,
_check_app = $(if $(filter-out $(KEYS),$(APPS)),$(error APP must be one of: all $(KEYS)))

# for_each_app <cargo args> — run a cargo command in each selected app dir,
# skipping apps that do not exist yet.
define for_each_app
	@$(_check_app)set -eu; for k in $(APPS); do \
	  d="apps/$$k-bench"; \
	  if [ ! -f "$$d/Cargo.toml" ]; then printf '\033[33mskip\033[0m %s (no %s)\n' "$$k" "$$d/Cargo.toml"; continue; fi; \
	  printf '\033[36m==> %s\033[0m cargo %s\n' "$$k" "$(1)"; \
	  (cd "$$d" && $(CARGO) $(1)); \
	done
endef

# cargo_tool <crate> — prebuilt binary via cargo-binstall when available, else build from source.
cargo_tool = if command -v cargo-binstall >/dev/null 2>&1; then $(CARGO) binstall --no-confirm $(1); else $(CARGO) install $(1) --locked; fi

.PHONY: check-diagrams check-shared check-static help prepare build run test check lint fmt fmt-md lint-md lint-sh
.PHONY: bundles update-e2e icon seed install-data fixtures fixtures-editor fixtures-images fixtures-files serve machine-info bench
.PHONY: bench-startup bench-scenario bench-size bench-build bench-test bench-iterate
.PHONY: bench-audit bench-soak health stats clean clean-results parity capture-tools summary

# ─── Build ──────────────────────────────────────────────────────────────────

# Every app is its own cargo project, so apps build side by side. Each build logs to
# $(BUILD_LOG_DIR)/<key>.log; a failed build prints the tail of its log and fails the target.
build: ## Release build of bench apps in parallel (APP=all|rune|cpui|gpui|gpui-fast; JOBS=4, 1 = sequential)
ifeq ($(JOBS),1)
	$(call for_each_app,build --release)
else
	@$(_check_app)mkdir -p $(BUILD_LOG_DIR); \
	printf '%s\n' $(APPS) | xargs -n1 -P$(JOBS) sh -c ' \
	  k=$$1; d="apps/$$k-bench"; log="$(BUILD_LOG_DIR)/$$k.log"; \
	  [ -f "$$d/Cargo.toml" ] || { printf "[%s] skip (no %s)\n" "$$k" "$$d/Cargo.toml"; exit 0; }; \
	  printf "[%s] cargo build --release\n" "$$k"; s=$$(date +%s); \
	  if (cd "$$d" && $(CARGO) build --release) >"$$log" 2>&1; then \
	    printf "[%s] done in %ss\n" "$$k" "$$(($$(date +%s) - s))"; \
	  else \
	    printf "[%s] FAILED after %ss, last lines of %s:\n" "$$k" "$$(($$(date +%s) - s))" "$$log"; \
	    tail -n 30 "$$log" | sed "s/^/[$$k] /"; exit 1; \
	  fi' _
endif
	@for k in $(APPS); do \
	  b="apps/$$k-bench/target/release/$$k-bench"; \
	  [ -f "$$b" ] && printf 'Binary %-12s %s (%s bytes)\n' "$$k-bench" "$$(du -h "$$b" | cut -f1)" "$$(stat -f%z "$$b" 2>/dev/null || stat -c%s "$$b")"; \
	done; true

run: ## Run one bench app (APP=gpui ARGS="--scenario=idle")
	@[ "$(APP)" != all ] || { echo "Usage: make run APP=<$(KEYS)> [ARGS=...]" >&2; exit 2; }
	@cd apps/$(APP)-bench && $(CARGO) run --release -- --db=../../$(SEED_DB) --http-base=http://127.0.0.1:$(PORT) $(ARGS)

check: ## cargo check all apps (APP=...)
	$(call for_each_app,check --all-targets)

test: ## Run tests in release mode (APP=...)
	$(call for_each_app,test --release)

# ─── Code Quality ───────────────────────────────────────────────────────────

lint: lint-md lint-sh ## Clippy (-D warnings) + Markdown + shell lint
	$(call for_each_app,clippy --all-targets -- -D warnings)

fmt: fmt-md ## Format Rust (cargo fmt) and Markdown (rumdl)
	$(call for_each_app,fmt --all)

lint-md: ## Lint Markdown with rumdl
	@rumdl check .

check-diagrams: ## Parse every Mermaid block in tracked Markdown (needs bun)
	@scripts/check-mermaid.sh

fmt-md: ## Format Markdown with rumdl
	@rumdl fmt .

lint-sh: ## Syntax-check scripts (bash -n, shellcheck if installed)
	@for f in scripts/*.sh; do bash -n "$$f"; done
	@if command -v shellcheck >/dev/null 2>&1; then shellcheck -x scripts/*.sh; \
	 else echo "shellcheck not installed; ran bash -n only (make prepare)"; fi

check-static: check-shared parity lint-md lint-sh ## Fast checks without cargo (Stop hook and CI)

check-shared: ## Verify the copies in apps/*/src match shared/ (term_input.rs, app_log.rs; SHA-256)
	@scripts/check-shared.sh

# ─── Fixtures ───────────────────────────────────────────────────────────────

seed: ## Generate the deterministic SQLite seed DB (SEED_DB=results/tmp/seed.db)
	@scripts/seed-db.sh $(SEED_DB)

install-data: ## Copy the seed DB (as battle.db, replaced) and the editor, image, and file fixtures into each app's data folder (APP_DATA_DIR, default ~/Library/Application Support/dev.battle.<key>)
	@$(_check_app)set -eu; for f in $(SEED_DB) $(EDITOR_DIR) $(IMAGES_DIR) $(FILES_DIR); do \
	  [ -e "$$f" ] || { echo "missing $$f: run make seed fixtures-editor fixtures-images fixtures-files" >&2; exit 1; }; \
	done; \
	for k in $(APPS); do \
	  d="$${APP_DATA_DIR:-$$HOME/Library/Application Support/dev.battle.$$k}"; \
	  mkdir -p "$$d"; cp "$(SEED_DB)" "$$d/battle.db"; \
	  mkdir -p "$$d/editor" "$$d/images" "$$d/files"; cp -R "$(EDITOR_DIR)/." "$$d/editor/"; cp -R "$(IMAGES_DIR)/." "$$d/images/"; cp -R "$(FILES_DIR)/." "$$d/files/"; \
	  printf '%s -> %s\n' "$$k" "$$d"; \
	done

fixtures: ## Generate HTTP JSON fixtures from the seed DB
	@scripts/http-fixtures.sh $(HTTP_DIR)

fixtures-editor: ## Generate plain.txt and sample.rs (10,000 lines each) for the editor scenarios
	@scripts/editor-fixtures.sh $(EDITOR_DIR)

fixtures-images: ## Generate 1,000 PNG thumbnails for the images scenario
	@scripts/image-fixtures.sh $(IMAGES_DIR)

fixtures-files: ## Generate CSV and Markdown fixtures for the file-processing scenarios
	@scripts/file-fixtures.sh $(FILES_DIR)

serve: ## Serve HTTP fixtures on 127.0.0.1 (PORT=8787)
	@[ -f "$(HTTP_DIR)/items.json" ] || scripts/http-fixtures.sh $(HTTP_DIR)
	@python3 -I scripts/http-server.py $(HTTP_DIR) --port $(PORT)

icon: ## Rebuild app icon, tray icons, and DMG backgrounds in assets/
	@scripts/make-icon.sh

# ─── Packaging ──────────────────────────────────────────────────────────────

bundles: $(if $(filter 1,$(SKIP_BUILD)),,build) ## Package .app and .dmg per app into dist/ (APP=...; SKIP_BUILD=1 reuses binaries; JOBS=4 apps at once)
	@$(_check_app)scripts/package-macos.sh --skip-build --jobs=$(JOBS) $(APPS)

update-e2e: ## Real update flow (0.1.0 -> signed 0.2.0, install, relaunch) in results/tmp/update-e2e (APP=...; SKIP_BUILD=1 reuses binaries)
	@$(_check_app)for k in $(APPS); do scripts/update-e2e.sh $(if $(filter 1,$(SKIP_BUILD)),,--build) $$k; done

# ─── Benchmarks ─────────────────────────────────────────────────────────────
# Run on AC power with other heavy apps closed. Never run in parallel with builds.

parity: ## Static parity check across the apps: crates, shared files, flags, scenarios, labels, screenshots (APP=...)
	@python3 -I scripts/parity-check.py --keys=$(subst $(space),$(comma),$(APPS))

capture-tools: ## List screenshot and screencast tools on this machine, with a recommendation
	@scripts/capture-tools.sh

summary: ## Summarize a results folder as Markdown tables (DIR=results/<date>)
	@test -n "$(DIR)" || { echo "usage: make summary DIR=results/<date>" >&2; exit 2; }
	@python3 -I scripts/summarize-results.py $(DIR) --keys=$(subst $(space),$(comma),$(APPS))

machine-info: ## Record machine info into results/<date>/machine.txt
	@mkdir -p results/$$(date +%F) && scripts/machine-info.sh results/$$(date +%F)/machine.txt

bench: ## Run every benchmark for the selected apps (APP=...)
	@$(_check_app)scripts/bench-all.sh $(APPS)

bench-startup: ## Startup benchmark (APP=...)
	@$(_check_app)for k in $(APPS); do scripts/bench-startup.sh $$k; done

bench-scenario: ## One scenario (APP=... SCENARIO=idle|scroll|db-load|http-load|...)
	@$(_check_app)for k in $(APPS); do scripts/bench-scenario.sh $$k $(SCENARIO); done

bench-size: ## Binary/bundle size and crate count (APP=...)
	@$(_check_app)for k in $(APPS); do scripts/bench-size.sh $$k; done

bench-build: ## Clean + incremental build time (APP=...; deletes the app's target/)
	@$(_check_app)for k in $(APPS); do scripts/bench-build.sh $$k; done

bench-test: ## Test build + run time, total build+test time (APP=...)
	@$(_check_app)for k in $(APPS); do scripts/bench-test.sh $$k; done

bench-iterate: ## Edit-to-screen loop without hot reload (debug build + launch) (APP=...)
	@$(_check_app)for k in $(APPS); do scripts/bench-iterate.sh $$k; done

bench-audit: ## cargo audit + deny + geiger, crate count (APP=...)
	@$(_check_app)for k in $(APPS); do scripts/bench-audit.sh $$k; done

bench-soak: ## Soak test: RSS and handles over time (APP=... SOAK_DURATION=3600 seconds)
	@$(_check_app)for k in $(APPS); do scripts/bench-soak.sh --duration=$(SOAK_DURATION) $$k; done

health: ## Project health from GitHub and crates.io (APP=...; needs gh login)
	@$(_check_app)for k in $(APPS); do scripts/project-health.sh $$k; done

# ─── Misc ───────────────────────────────────────────────────────────────────

prepare: ## Install required tools (Homebrew + cargo)
	@command -v hyperfine >/dev/null 2>&1 || brew install hyperfine
	@command -v jq        >/dev/null 2>&1 || brew install jq
	@command -v shellcheck >/dev/null 2>&1 || brew install shellcheck
	@command -v rumdl     >/dev/null 2>&1 || $(CARGO) install rumdl --locked
	@command -v cargo-packager >/dev/null 2>&1 || $(CARGO) install cargo-packager --locked
	@command -v uv        >/dev/null 2>&1 || brew install uv
	@command -v cargo-audit  >/dev/null 2>&1 || $(call cargo_tool,cargo-audit)
	@command -v cargo-deny   >/dev/null 2>&1 || $(call cargo_tool,cargo-deny)
	@command -v cargo-geiger >/dev/null 2>&1 || $(call cargo_tool,cargo-geiger)
	@xcrun --find metal >/dev/null 2>&1 || echo "warning: Metal toolchain missing (needed by gpui); install full Xcode"
	@echo "Tools ready."

stats: ## Show binary sizes and target/ size per app
	@for k in $(KEYS); do \
	  d="apps/$$k-bench"; [ -d "$$d" ] || continue; \
	  b="$$d/target/release/$$k-bench"; \
	  printf '%-6s binary %-8s target %s\n' "$$k" \
	    "$$( [ -f "$$b" ] && du -h "$$b" | cut -f1 || echo '-')" \
	    "$$(du -sh "$$d/target" 2>/dev/null | cut -f1 || echo '-')"; \
	done

clean: ## cargo clean in the selected apps (APP=...)
	$(call for_each_app,clean)

clean-results: ## Remove temporary fixtures (results/tmp); dated results are kept
	@rm -rf results/tmp && echo "Removed results/tmp"

# ─── Help ───────────────────────────────────────────────────────────────────

help: ## Show this help
	@printf '\033[33mUsage:\033[0m make \033[36m<target>\033[0m [APP=all|$(subst $() ,|,$(KEYS))]\n'
	@awk -F ':.*## ' '/^[a-zA-Z0-9_-]+:.*## / {printf " \033[36m%-16s\033[0m %s\n", $$1, $$2}' $(MAKEFILE_LIST)
	@printf '\033[33mExamples:\033[0m\n'
	@printf ' \033[36mmake build APP=gpui\033[0m\n'
	@printf ' \033[36mmake serve\033[0m  (in another terminal, before HTTP scenarios)\n'
	@printf ' \033[36mmake bench-scenario APP=cpui SCENARIO=db-load\033[0m\n'
