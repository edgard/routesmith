# Design

## Context

`analysis/remote.rs` builds a provider list and `analysis.rs` can append preservation messages to the same reason. Batch Review, individual Review and Library render this text directly. In `browse.rs` any nonempty note suppresses the stops section. Tile attribution is independent. See proposal.md for the user impact.

## Goals / Non-Goals

**Goals:** Use one presentation rule for the three route surfaces, preserve useful explanations and attribution, and reduce repetition within each decision.

**Non-Goals:** No new screens, required clicks, visual redesign, persisted schema changes, new provider lookups or changes to approval logic. Do not edit rider-authored strings.

## Decisions

1. **Separate presentation from stored evidence.** Use a shared read-only formatter for known generated source sequences and preservation messages, with the current field scope. Preserve unfamiliar or mixed legacy text intact rather than splitting arbitrary prose on punctuation. Do not infer sources from enabled services or invent reasons. Keep protection and gap messages relevant to requested fields. Do not rewrite evidence or alter draft identity to change wording.
2. **Keep attribution local.** Check the applicable provider and offline package requirements before moving notices. Retain required wording, links and placement; if uncertain, keep the visible notice. Deduplicate identical credits within the relevant view only. Put optional provenance in keyboard-accessible route details, not a global credits page or hover-only tooltip. Leave map attribution independent, including expanded maps.
3. **Put the change first.** Use an additive label such as “Add stop: Lookout” rather than “stops · Keep existing stops → Lookout”. Preserve exact before/after text for replacements. Render existing stops independently of notes in the scrollable Library content. Use route IDs for ambiguous or missing titles and wherever identity is required, not as a universal suffix.
4. **Edit by decision, not word count.** Use existing headings, status rows, Details and Advanced. Remove repeated account breadcrumbs only when the account remains clear in the same context. Keep confirmations self-contained, including full restore identity, irreversible effects and the distinction between Stop and undo. Preserve effective policy-driven disclosures instead of replacing them with generic provider descriptions. Keep optional help outside the primary action path.

## Risks / Trade-offs

- Legacy text may remain longer → prefer intact meaning over silent loss; exercise mixed and unknown fixtures.
- Short labels may obscure namesakes or offscreen scope → verify disambiguation visually and in accessible names before approval.
- More visible stops can overflow → test long lists, notices and actions at minimum size with keyboard scrolling and enlarged text.
- Shortening shared dialogs can remove context from another entry point → exercise each affected decision independently in connected-style fixtures and offline Preview.

## Migration Plan

No migration. Ship and, if necessary, revert the presentation changes together with their fixtures; existing profiles and approvals need no conversion.
