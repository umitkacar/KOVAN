# Keep Make from regenerating vendored release files via its built-in .y.c rule.
.SUFFIXES:

.PHONY: all rust core test check-core integration demo check check-docs
OUT := $(if $(CARGO_TARGET_DIR),$(abspath $(CARGO_TARGET_DIR)),$(CURDIR)/target)
CORE := $(OUT)/core/tmux
CORE_INPUTS := $(wildcard vendor/tmux/* vendor/tmux/compat/* vendor/tmux/etc/*)
export PATH := $(OUT)/core:$(PATH)
export CARGO_NET_OFFLINE := true

all: rust
core: $(CORE)

$(CORE): scripts/build-core.sh $(CORE_INPUTS)
	bash scripts/build-core.sh

rust: core
	bash scripts/build-release.sh

test: core
	cargo test --locked --offline
	cargo build --locked --offline
	$(MAKE) integration KOVAN_BIN="$(OUT)/debug/kovan"

KOVAN_BIN ?= $(OUT)/debug/kovan

integration: core
	bash tests/assertions.sh
	bash tests/macos_target.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/doctor.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/doctor-path.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/temp-growth.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/smoke.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/start.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/report.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/hook.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/join.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/timeline.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/question.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/same_folder.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/snapshot.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/follow.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/behind_shell.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/screens.sh
	KOVAN_BIN="$(KOVAN_BIN)" python3 tests/wire.py
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/cut_answers.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/slow_server.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/window_sidebar.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/printed.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/snapshot_operator.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/views.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/plain_tmux.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/move-recovery.sh
	KOVAN_BIN="$(KOVAN_BIN)" python3 tests/review_open.py
	KOVAN_BIN="$(KOVAN_BIN)" python3 tests/last_layout.py
	KOVAN_BIN="$(KOVAN_BIN)" python3 tests/experience.py
	KOVAN_BIN="$(KOVAN_BIN)" python3 tests/demo.py
	python3 tests/iterm2-desk.py
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/desk.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/desk.sh operator
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/readonly.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/workflow.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/workspace.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/auto_checkpoint.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/unsaved.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/cut_save.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/resume_offer.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/kept.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/own-window.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/launch.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/folder_names.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/launch_shared.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/launch_wait.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/launch_name.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/of_a_session.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/settings.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/settings_screen.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/sidebar_race.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/flow.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/flow_claims.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/machines.sh
	KOVAN_BIN="$(KOVAN_BIN)" bash tests/install.sh

check-core: rust
	cargo test --locked --offline
	$(MAKE) integration KOVAN_BIN="$(OUT)/release/kovan"

check: core check-vendor check-docs
	cargo fmt --all --check
	cargo clippy --offline --locked --all-targets -- -D warnings
	$(MAKE) check-core
	bash tests/source-path.sh
	bash tests/signature.sh
	bash tests/core-links.sh

PREFIX ?= $(HOME)/.local
.PHONY: install
install: rust
	bash scripts/install.sh "$(OUT)/release/kovan" "$(PREFIX)"

.PHONY: package deb check-package check-deb
package deb: check-vendor rust
	python3 -IB scripts/package.py "$(OUT)" $@

check-package: package
	bash tests/package.sh "$(OUT)"

check-deb: package deb
	bash tests/package.sh "$(OUT)" deb

.PHONY: dmg
dmg: package
	bash scripts/dmg.sh "$(OUT)"

.PHONY: distribution
distribution:
	python3 -IB scripts/distribute.py "$(OUT)/dist" "$(OUT)/distribution"

# The signed release from end to end, with made-up files and keys. Needs no build.
.PHONY: check-signature
check-signature:
	bash tests/signature.sh

demo: rust
	"$(OUT)/release/kovan" demo

# Links, counts, and the knowledge graph against the program itself. No build, no network.
check-docs:
	python3 -IB scripts/check-docs.py
	python3 -IB scripts/docs-graph.py --check

.PHONY: check-vendor
check-vendor:
	bash scripts/check-vendor.sh
