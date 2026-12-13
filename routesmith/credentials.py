"""Optional provider keys. Bind saved AI keys to the configured endpoint."""

import hashlib
import os

import keyring

from .ai import AI
from .enrichment import Enricher


def ai_label() -> str:
    endpoint = (
        os.getenv("OPENAI_API_BASE") or os.getenv("OPENAI_BASE_URL") or "https://api.openai.com/v1"
    )
    return "ai-" + hashlib.sha256(endpoint.rstrip("/").encode()).hexdigest()


def read(label: str) -> str | None:
    try:
        return keyring.get_password("routesmith", label)
    except Exception:
        # Optional providers can be absent, including on machines with no keyring.
        return None


def store(label: str, secret: str) -> None:
    try:
        keyring.set_password("routesmith", label, secret)
        if read(label) == secret:
            return
    except Exception:
        pass
    raise RuntimeError("The system keyring did not retain the credential.")


def configure(ai: AI, enricher: Enricher) -> None:
    ai.api_key = os.getenv("OPENAI_API_KEY") or read(ai_label())
    enricher.nextgis_key = os.getenv("ROUTESMITH_NEXTGIS_KEY") or read("nextgis") or ""
