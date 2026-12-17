import type { Change, Entry, Preferences, Schedule } from './types'
export type Activity = 'analyze' | 'auto' | 'apply' | 'restore' | 'resolve' | 'remove'
export const label = {
  analyze: 'Read-only analysis',
  auto: 'Full Auto',
  apply: 'Review',
  restore: 'Restore',
  resolve: 'Recovery',
  remove: 'Duplicates',
}
export function quantity(count: number, noun: string) {
  return count.toLocaleString('en-US') + ' ' + noun + (count === 1 ? '' : 's')
}
export const fieldNames = { title: 'Title', description: 'Description', stops: 'Stops', deletion: 'Deletion' }
export const date = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' })
export function cost(run: Entry) {
  if (!run.requests) return 'No AI requests'
  return run.cost == null ? 'Estimate unavailable' : '$' + run.cost.toFixed(3) + ' USD'
}
export function usage(run: Entry) {
  if (!run.requests) return 'No AI requests'
  return quantity(run.requests, 'AI request') + ' · ' + cost(run)
}
export function categories(prefs: Preferences) {
  return [prefs.titles && 'titles', prefs.descriptions && 'descriptions', prefs.stops && 'stops']
    .filter(Boolean)
    .join(', ')
}
export function scheduleLabel(schedule?: Schedule) {
  if (!schedule) return 'No registered job or next run'
  if (schedule.enabled && schedule.state === 'on')
    return [
      schedule.time + ' local',
      schedule.next ? 'Next ' + schedule.next : 'No next run',
      schedule.latest && 'Last ' + schedule.latest,
    ]
      .filter(Boolean)
      .join(' · ')
  return schedule.message || 'No registered job or next run'
}
export const statusLabel = {
  completed: 'Completed',
  unchanged: 'Up to date',
  stopped: 'Stopped',
  failed: 'Failed',
  unresolved: 'Needs verification',
  paused: 'Paused',
}
export function outcome(run: Entry) {
  return statusLabel[run.status] || 'Completed'
}
export function changes(run: Entry) {
  return (
    quantity(run.checked, 'route') +
    ' checked · ' +
    (run.updated || 0) +
    ' updated · ' +
    (run.deleted || 0) +
    ' deleted'
  )
}
export const restorable = (run: Entry) =>
  (run.changes || []).filter(
    (change) =>
      change.field !== 'deletion' &&
      (run.status === 'paused' ? change.status === 'prepared' : change.restorable),
  )
export function summary(items: Change[]) {
  const count = new Set(items.map((item) => item.id)).size
  return quantity(items.length, 'edit') + ' on ' + quantity(count, 'route')
}

export const publicService = 'https://nominatim.openstreetmap.org/reverse'
export function publicHost(value: string) {
  try {
    return /(^|\.)nominatim\.openstreetmap\.org\.*$/i.test(new URL(value).hostname)
  } catch {
    return false
  }
}
export function geocodingDisclosure(prefs: Preferences, manualCount?: number) {
  const destination = prefs.geocoder
  if (!destination) return ''
  if (publicHost(destination)) {
    if (manualCount === undefined) return 'Automatic runs skip Public Nominatim.'
    if (manualCount > 5) return 'Public Nominatim is skipped for more than five active routes.'
    return 'Public Nominatim receives exact points for public rides only.'
  }
  return (
    destination +
    ' · Exact points for ' +
    (prefs.private_points ? 'all rides, including private rides' : 'public rides only')
  )
}
