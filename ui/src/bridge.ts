import { invoke } from '@tauri-apps/api/core'
import type { Collection, Preferences, Provider, Query, EditField } from './types'
export type Edit =
  | { type: 'create'; kind: Collection['kind']; name: string; query: Query | null }
  | { type: 'change'; id: string; name: string; query: Query | null }
  | { type: 'delete'; id: string }
  | { type: 'move'; ids: string[]; folder: string | null }
  | { type: 'favorite'; id: string; value: boolean }
  | { type: 'tag'; ids: string[]; tag: string; add: boolean }
  | { type: 'archive'; ids: string[]; value: boolean }

type Scope = { account: string; version: string }
export type Plan =
  | { type: 'apply'; id: string; fields: EditField[]; alternate: boolean }
  | { type: 'remove'; copy: string; keeper: string }
  | { type: 'restore'; run: string; ids: string[]; fields: EditField[]; resume: boolean }
export type Work =
  | { type: 'analyze' | 'auto' }
  | { type: 'confirm'; token: string; export: false }
  | { type: 'resolve'; run: string; end: boolean }
export type Scoped =
  | { type: 'disconnect' | 'clear' | 'grant' | 'backup' | 'replace' | 'map' }
  | Plan
  | { type: 'analyze' | 'auto'; nonce: number }
  | { type: 'resolve'; run: string; end: boolean }
  | { type: 'schedule'; enabled: boolean }
  | { type: 'refresh'; checks: boolean; nonce: number }
  | { type: 'preferences'; prefs: Preferences }
  | { type: 'edit'; edit: Edit }
  | { type: 'export'; ids: string[] }
  | { type: 'provider'; provider: Provider; change: boolean; key: string | null }
  | { type: 'confirm'; token: string; export: boolean; nonce?: number }
type Request =
  | (Scoped & { scope: Scope })
  | { type: 'connect'; previous: Scope | null; email: string; password: string }
  | { type: 'open' | 'progress' | 'stamp' }
  | { type: 'announceCounts'; matching: number; selected: number }
  | { type: 'revoke'; account: string }
  | { type: 'cancel'; token: string }
  | { type: 'stop'; account: string; job: string }
export function call<T>(action: Request): Promise<T> {
  return invoke<T>('request', { action })
}
