"""Estimate AI costs per stage using configured or built-in USD rates per million tokens."""

import json
import math
import os
from dataclasses import dataclass, field
from typing import Any


def _pricing() -> dict[str, tuple[float, float, float]]:
    try:
        table = json.loads(os.getenv("ROUTESMITH_PRICING", "{}"))
        # Standard short-context USD rates checked 2026-12-13. Never assume
        # a compatible endpoint uses OpenAI pricing, even for the same model ID.
        endpoint = (
            os.getenv("OPENAI_API_BASE")
            or os.getenv("OPENAI_BASE_URL")
            or "https://api.openai.com/v1"
        )
        prices = {}
        if endpoint.rstrip("/") == "https://api.openai.com/v1":
            prices.update({"gpt-6.2-sol": (2.0, 0.10, 10.0), "gpt-5.4-mini": (0.75, 0.075, 4.50)})
        for model, rates in table.items():
            triple = rates["input"], rates.get("cached_input", rates["input"]), rates["output"]
            if not all(type(p) in (float, int) and math.isfinite(p) and p >= 0 for p in triple):
                raise ValueError
            prices[model] = triple
        return prices
    except (ValueError, KeyError, TypeError, AttributeError, OverflowError):
        raise RuntimeError(
            "Invalid ROUTESMITH_PRICING. Specify input, optional cached_input and output "
            "rates in USD per million tokens for each model."
        ) from None


@dataclass
class StageUsage:
    requests: int = 0
    input_tokens: int = 0
    cached_input_tokens: int = 0
    output_tokens: int = 0
    estimated_cost: float | None = 0.0


@dataclass
class Usage:
    requests: int = 0
    tokens: int = 0
    by_stage: dict[tuple[str, str], StageUsage] = field(default_factory=dict)
    _rates: dict[str, tuple[float, float, float]] | None = field(default=None, repr=False)

    def start(self, stage: str, model: str) -> StageUsage:
        if self._rates is None:
            self._rates = _pricing()
        stats = self.by_stage.setdefault((stage, model), StageUsage())
        self.requests += 1
        stats.requests += 1
        return stats

    def record(self, model: str, stats: StageUsage, usage: Any) -> None:
        if usage is None:
            stats.estimated_cost = None
            return
        total = usage.prompt_tokens
        cached = getattr(usage.prompt_tokens_details, "cached_tokens", None) or 0
        output = usage.completion_tokens
        if any(type(n) is not int or n < 0 for n in (total, cached, output)) or cached > total:
            stats.estimated_cost = None
            return
        self.tokens += total + output
        stats.input_tokens += total - cached
        stats.cached_input_tokens += cached
        stats.output_tokens += output
        prices = self._rates.get(model) if self._rates else None
        if prices is None or stats.estimated_cost is None:
            stats.estimated_cost = None
        else:
            stats.estimated_cost += (
                (total - cached) * prices[0] + cached * prices[1] + output * prices[2]
            ) / 1_000_000

    @property
    def estimated_cost(self) -> float | None:
        total = 0.0
        for row in self.by_stage.values():
            if row.estimated_cost is None:
                return None
            total += row.estimated_cost
        return total
