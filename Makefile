.PHONY: help install dev lint format typecheck check test benchmark benchmark-saved clean run schedule-install schedule-remove

PYTHON ?= python3
VENV := .venv
BIN := $(VENV)/bin

help: ## Show this help
	@grep -E '^[a-zA-Z_-]+:.*?## .*$$' $(MAKEFILE_LIST) | sort | awk 'BEGIN {FS = ":.*?## "}; {printf "\033[36m%-15s\033[0m %s\n", $$1, $$2}'

$(BIN)/python:
	$(PYTHON) -m venv $(VENV)

install: $(BIN)/python ## Install the CLI and runtime dependencies
	$(BIN)/python -m pip install .

dev: $(BIN)/python ## Install the CLI and development dependencies
	$(BIN)/python -m pip install ".[dev]"

lint: ## Check style
	$(BIN)/ruff check .
	$(BIN)/ruff format --check .

format: ## Format and fix style
	$(BIN)/ruff check --fix .
	$(BIN)/ruff format .

typecheck: ## Check types
	$(BIN)/basedpyright

test: ## Run offline tests
	$(BIN)/python -m pytest -q

check: lint typecheck test ## Run lint, formatting checks, type checks and offline tests

benchmark: ## Replay 60 synthetic tours offline
	$(BIN)/python -m scripts.benchmark

benchmark-saved: ## Measure saved Komoot tours without edits, map queries or AI calls
	$(BIN)/python -m scripts.benchmark_saved

schedule-install: $(BIN)/python ## Install a separate daily macOS sync at 08:00 local time
	$(BIN)/python -m routesmith.scheduler install

schedule-remove: $(BIN)/python ## Stop and remove the macOS sync
	$(BIN)/python -m routesmith.scheduler remove

clean: ## Remove the project virtual environment, build output and test caches
	rm -rf $(VENV) build routesmith.egg-info .pytest_cache .ruff_cache
	find routesmith tests scripts -type d -name "__pycache__" -exec rm -rf {} +

run: $(BIN)/python ## Run from source (defaults to live sync including permanent duplicate deletion)
	$(BIN)/python -m routesmith $(ARGS)
