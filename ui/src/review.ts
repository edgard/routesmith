import type { Route, Suggestion } from './types'

export const fields = ['title', 'description', 'stop'] as const
export type Field = (typeof fields)[number]
export type Draft = { selected: Field[]; title: string | null }

export function eligible(route: Route, proposal: Suggestion | undefined): Field[] {
  if (route.archived || !proposal) return []
  return fields.filter((field) => {
    const text = proposal[field]?.trim()
    if (!text) return false
    switch (field) {
      case 'title':
        return !proposal.protection && text !== route.title.trim()
      case 'description':
        return text !== route.description.trim()
      case 'stop':
        return !route.stops.some((s) => s.name.trim() === text)
    }
  })
}

/** Reuse a draft only while its account, tour revision and proposal still match. */
export function draftKey(account: string, route: Route, proposal: Suggestion | undefined) {
  return JSON.stringify([account, route.id, route.revision, proposal])
}

export function toggle(draft: Draft, field: Field): Draft {
  const selected = draft.selected.includes(field)
    ? draft.selected.filter((name) => name !== field)
    : [...draft.selected, field]
  return { ...draft, selected }
}

/** The host has verified the write and re-evaluated the remaining suggestions.
 * Keep choices only where the evidence and proposed value are still identical. */
export function remainingDraft(route: Route, prior: Suggestion, next: Suggestion, draft?: Draft): Draft {
  const stable = (field: Field) =>
    prior.reason === next.reason &&
    prior[field] === next[field] &&
    (field !== 'title' || (prior.alternate === next.alternate && prior.protection === next.protection)) &&
    (field !== 'stop' || JSON.stringify(prior.waypoint) === JSON.stringify(next.waypoint))
  return {
    selected: eligible(route, next).filter(
      (field) => stable(field) && (!draft || draft.selected.includes(field)),
    ),
    title: stable('title') && draft?.title === next.alternate ? draft.title : next.title,
  }
}
