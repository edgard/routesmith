# Proposal

## Why

A rider who wants to browse after signing in has to dismiss optional service setup. Common actions also interrupt work with receipts, repeated comparisons and lost selections. These interruptions add up even when everything succeeds.

## What Changes

- Open the library directly after successful sign-in and refresh. Keep optional services discoverable without a second onboarding step.
- Replace routine success and empty-state dialogs with accessible feedback in the current workspace. Keep details, recovery and actionable failures visible.
- Preserve still-matching selections across tagging, moving and inspection; support several tag changes together. Clear completed maintenance selections without losing unresolved work or changing a newer selection.
- Open duplicate comparison directly, retaining explicit irreversible decisions. Simplify GPX results and reuse one preview surface around the native picker.
- Separate routine preferences from advanced configuration; provide direct backup actions and fewer nested forms.
- Standardize action names, empty states and progress. Limit routine feedback to one replaceable line without hiding failures or recovery. Keep long-running work observable while the rider browses. Measure activations from named starting states using a shared acceptance matrix.
- Permit an explicitly labeled native export action to finish conflict-free GPX export only when its meaning is verified. Otherwise keep a distinct final confirmation.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workspace`: Library-first onboarding, settings hierarchy and consistent feedback.
- `route-library`: Continuous organization and nonblocking export results.
- `duplicate-review`: Direct comparison and a useful empty state.

## Impact

Touches native Library, Settings, Review, History, controller outcomes, local organization edits, user documentation and offline workflows. Provides the feedback pattern for `streamline-route-maintenance`; does not change remote authority, provider policy or scheduling. No new runtime or external service.

Future work (UX12): permanent intentional duplicate retention needs a separate policy for pair identity, changed evidence and scheduled deletion. This change keeps **Keep both for now** temporary and does not create an exemption.
