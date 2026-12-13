"""One automatic sync, with separate setup and recovery commands."""

import logging
import re
from collections.abc import Callable
from contextlib import ExitStack
from dataclasses import dataclass, field
from getpass import getpass
from typing import Annotated

import typer
from rich.console import Console

from . import credentials
from .ai import AI
from .cache import Cache
from .enrichment import Enricher
from .komoot import Komoot, login as store_login
from .sync import Report, Sync
from .usage import Usage

app = typer.Typer(
    help=(
        "With no command, Routesmith runs sync immediately. "
        "It updates your planned Komoot tours and permanently deletes older exact duplicates."
    ),
    add_completion=False,
    pretty_exceptions_enable=False,
)
cache_app = typer.Typer(help="Manage the local cache for all accounts.")
app.add_typer(cache_app, name="cache")
console = Console(markup=False, highlight=False)


@dataclass(frozen=True)
class Options:
    expected_account: str | None = None
    rollback: str | None = None


@dataclass
class Outcome:
    report: Report = field(default_factory=Report)
    usage: Usage = field(default_factory=Usage)
    problems: list[str] = field(default_factory=list)
    error: Exception | KeyboardInterrupt | None = None

    @property
    def status(self) -> int:
        if isinstance(self.error, KeyboardInterrupt):
            return 130
        return int(self.error is not None or bool(self.report.failed or self.report.deferred))


def execute(options: Options, progress: Callable[[str], None]) -> Outcome:
    """The terminal and scheduler run the same noninteractive maintenance."""
    logging.getLogger("kompy").setLevel(logging.ERROR)
    outcome = Outcome()
    try:
        with ExitStack() as stack:
            remote = Komoot.connect()
            stack.callback(remote.close)
            if options.expected_account is not None and remote.account != options.expected_account:
                raise RuntimeError("Scheduled Komoot account changed. Reinstall the schedule.")
            cache = stack.enter_context(Cache(remote.account))
            ai = AI()
            stack.callback(ai.close)
            outcome.usage = ai.usage
            enricher = Enricher(cache, remote.highlight)
            stack.callback(enricher.close)
            if options.rollback is None:
                credentials.configure(ai, enricher)
            runner = Sync(remote, cache, enricher, ai, lambda _: None, on_progress=progress)
            try:
                runner.run(rollback=options.rollback)
            finally:
                outcome.report = runner.report
                outcome.problems = runner.problems
    except (Exception, KeyboardInterrupt) as exc:
        outcome.error = exc
    return outcome


def _count(n: int, label: str) -> str:
    return f"{n} {label}" if n == 1 else f"{n} {label}s"


def _reason(error: Exception) -> str:
    # Provider adapters strip credentials and URLs before raising RuntimeError.
    if isinstance(error, RuntimeError):
        return str(error)
    return f"Unexpected error ({type(error).__name__})."


def _summary(result: Outcome, *, undo: bool) -> None:
    r = result.report
    restored = r.restored or r.notes_restored
    changed = r.renamed or r.enriched or r.deleted or restored
    if isinstance(result.error, KeyboardInterrupt):
        console.print("Interrupted. Routesmith will check unfinished changes next time.")
    elif result.status:
        console.print("Some changes could not be completed." if changed else "Could not finish.")
    elif undo or restored:
        console.print("Undo complete." if restored else "No changes could be restored.")
    elif not r.total:
        console.print("No planned tours found in Komoot.")
    elif r.awaiting_maps:
        console.print(f"Checked {_count(r.total, 'planned tour')} with limited map data.")
    elif changed:
        console.print(f"Sync complete. Checked {_count(r.total, 'planned tour')}.", style="green")
    elif not (r.quality and r.quality.incomplete_timelines):
        console.print(f"Up to date. Checked {_count(r.total, 'planned tour')}.", style="green")
    else:
        console.print(f"Checked {_count(r.total, 'planned tour')}. No changes made.")

    for batch, count in r.recovered_edits.items():
        console.print(f"Confirmed previously saved route edits on {_count(count, 'tour')}.")
        if not (undo or restored):
            console.print(f"Undo that earlier batch with routesmith undo {batch}", style="dim")
    if r.renamed:
        console.print(f"Renamed {_count(r.renamed, 'tour')}.")
    if r.enriched:
        details = [
            _count(n, label)
            for n, label in (
                (r.descriptions, "description"),
                (r.waypoints, "waypoint"),
                (r.places, "native place"),
                (r.links, "Highlight link"),
                (r.retired, "retired label"),
            )
            if n
        ]
        console.print(f"Updated {_count(r.enriched, 'tour')} · {', '.join(details)}.")
    if r.deleted:
        console.print(f"Permanently deleted {_count(r.deleted, 'exact duplicate')}.")
    if r.restored:
        console.print(f"Restored {_count(r.restored, 'title')}.")
    if r.notes_restored:
        console.print(f"Restored notes and stops on {_count(r.notes_restored, 'tour')}.")
    if undo and r.skipped:
        console.print(f"Skipped {_count(r.skipped, 'tour')} during undo.")
    if r.quality and (n := r.quality.incomplete_timelines):
        console.print(f"Left notes unchanged on {_count(n, 'tour')} with unclear stop data.")
    if r.awaiting_maps:
        console.print(r.map_reason, style="yellow")
        pending = []
        if r.map_titles:
            pending.append(_count(len(r.map_titles), "title"))
        if r.map_notes:
            pending.append(f"stops on {_count(len(r.map_notes), 'tour')}")
        console.print(
            f"Routesmith will retry map checks for {_count(r.awaiting_maps, 'tour')} next sync."
        )
        console.print(f"Still to check · {' and '.join(pending)}.")
    if r.renamed or r.enriched:
        console.print(
            f"Undo title and note changes with routesmith undo. Run ID {r.run_id}", style="dim"
        )
    if result.usage.requests:
        cost = result.usage.estimated_cost
        price = f"estimated cost ${cost:.4f}" if cost is not None else "cost unavailable"
        console.print(f"{_count(result.usage.requests, 'AI request')} · {price}", style="dim")
    if isinstance(result.error, Exception):
        console.print(_reason(result.error), style="red")
    for problem in result.problems[:3]:
        console.print(problem, style="red")
    if r.failed or r.deferred:
        issues = [
            f"{n} {label}" for n, label in ((r.failed, "failed"), (r.deferred, "postponed")) if n
        ]
        console.print(f"{', '.join(issues)}. Routesmith will check again next time.")


def _run(options: Options) -> None:
    action = "Restoring saved edits" if options.rollback else "Syncing your planned tours"
    if console.is_terminal:
        with console.status(f"{action}…") as status:
            result = execute(options, status.update)
    else:
        console.print(f"{action}…")
        result = execute(options, lambda _: None)
    _summary(result, undo=options.rollback is not None)
    if options.rollback is None:
        console.print(
            "Map data © OpenStreetMap contributors · https://osm.org/copyright", style="dim"
        )
    if result.status:
        raise typer.Exit(result.status)


@app.callback(invoke_without_command=True)
def root(ctx: typer.Context) -> None:
    if ctx.invoked_subcommand is None:
        sync()


@app.command()
def sync() -> None:
    """Update titles, descriptions and stops. Permanently delete older exact duplicates.

    The tour with the highest numeric ID survives each exact match.
    """
    _run(Options())


@app.command()
def undo(
    batch: Annotated[
        str,
        typer.Argument(
            help="Use last or a run ID. Optionally append :titles, :descriptions or :waypoints."
        ),
    ] = "last",
) -> None:
    """Restore titles, descriptions and stops. Deleted tours cannot be restored.

    The latest batch is selected before filtering by field. Restoring a description or
    waypoint pauses both kinds of updates for that tour until the track or sport changes.
    """
    if not re.fullmatch(r"(last|[0-9a-f]{16})(:(titles|descriptions|waypoints))?", batch):
        raise typer.BadParameter("Use last or a run ID, optionally followed by a field.")
    _run(Options(rollback=batch))


def _save_key(name: str, label: str) -> None:
    value = getpass(f"{name} API key (Enter to skip): ").strip()
    if not value:
        console.print(f"{name} key unchanged.")
        return
    credentials.store(label, value)
    console.print(f"Saved the {name} key in the system keyring.")


@app.command()
def login(
    komoot: Annotated[bool, typer.Option("--komoot", help="Sign in to Komoot.")] = False,
    ai: Annotated[bool, typer.Option("--ai", help="Save your AI provider key.")] = False,
    nextgis: Annotated[
        bool, typer.Option("--nextgis", help="Set up the optional backup map service.")
    ] = False,
) -> None:
    """Save credentials in the system keyring. Choose services or omit options for all three."""
    if not (komoot or ai or nextgis):
        komoot = ai = nextgis = True
    try:
        if komoot:
            store_login(typer.prompt("Komoot email"), getpass("Komoot password: "))
            console.print("Signed in to Komoot.")
        if ai:
            _save_key("AI", credentials.ai_label())
        if nextgis:
            _save_key("NextGIS (optional)", "nextgis")
    except RuntimeError as exc:
        console.print(_reason(exc), style="red")
        raise typer.Exit(1) from None


@cache_app.command("clear")
def clear_cache() -> None:
    """Clear cached data for all accounts. Keep logins, saved decisions and undo history."""
    try:
        with Cache("") as cache:
            cache.clear()
        console.print("Cache cleared. Saved titles, history and logins retained.")
    except Exception as exc:
        console.print(_reason(exc), style="red")
        raise typer.Exit(1) from None


def main() -> None:
    app()
