export type Point = { lat: number; lon: number; ele: number | null }
export type Stop = { name: string; lat: number; lon: number }
export type Route = {
  id: string
  revision: string
  title: string
  sport: string
  place: string
  visibility: string
  distance: number
  ascent: number
  description: string
  segments: Point[][]
  stops: Stop[]
  favorite: boolean
  folder: string | null
  tags: string[]
  archived: boolean
  status: string
  hasSuggestion?: boolean
  analyzed?: boolean
}
export type Pair = { keeper: Route; copy: Route }
export type View = 'list' | 'grid' | 'map'
export type Query = {
  base: string
  search: string
  sport: string
  distance: string
  ascent: string
  near: boolean
  status: string
}
export type Collection = { id: string; name: string; kind: 'folder' | 'smart' | 'tag'; query: Query | null }
export type Home = { name: string; lat: number; lon: number; radius: number }
export type Preferences = {
  view: View
  imperial: boolean
  home: Home | null
  titles: boolean
  descriptions: boolean
  stops: boolean
  notifications: boolean
  time: string
  ai: string
  model: string
  analyst: string
  analyst_input?: number | null
  analyst_output?: number | null
  map_path?: string
  geocoder?: string
  private_points?: boolean
  nextgis?: boolean
  input_rate: number | null
  output_rate: number | null
  overpass: string
  wikidata: string
  agent: string
}
export type Assignment = Pick<Route, 'favorite' | 'folder' | 'tags' | 'archived'>
export type EditField = 'title' | 'description' | 'stops'
export type Change = {
  id: string
  title: string
  field: EditField | 'deletion'
  before: string
  after: string
  status: string
  restorable: boolean
}
export type Schedule = {
  enabled: boolean
  available: boolean
  state: 'off' | 'on' | 'suspended' | 'unavailable' | 'repair'
  account: string | null
  time: string | null
  next: string | null
  message: string
  latest: string | null
  revision: string | null
}
export type Entry = {
  id: string
  at: number
  source: string
  checked: number
  archived: number
  pairs: number
  status: 'completed' | 'unchanged' | 'stopped' | 'failed' | 'unresolved' | 'paused'
  updated: number
  deleted: number
  changes: Change[]
  parent: string | null
  requests: number
  cost: number | null
  deferred: number
  gaps?: Record<string, string[]>
  proposed: number
  message: string
  input_tokens: number
  output_tokens: number
}
export type Snapshot = {
  stamp?: string
  account: string
  version: string
  synthetic: boolean
  connected?: boolean
  inventory: { routes: Omit<Route, keyof Assignment | 'status'>[]; refreshed: number | null }
  organization: { collections: Collection[]; assignments: Record<string, Assignment> }
  preferences: Preferences
  policy: { enabled: boolean; revision: number }
  pairs: { keeper: string; copy: string }[]
  history: Entry[]
  schedule?: Schedule
  suggestions?: Record<string, Suggestion>
  analyzed?: string[]
  data: string
  cache: string
  bytes: number
}
export type Page = 'library' | 'auto' | 'settings' | 'duplicates' | 'history' | 'review' | 'inspect'
export type Suggestion = {
  title: string | null
  alternate: string | null
  description: string | null
  stop: string | null
  waypoint?: Stop | null
  reason: string
  protection: string | null
}
export type Provider = 'ai' | 'nextgis'
export type Tab = 'library' | 'automation' | 'connections'
export type Preview = { token: string; title?: string; message: string }
export type Progress = {
  account: string
  job: string
  sequence: number
  completed: number
  total: number
  finished: boolean
  failed?: boolean
  phase?: string
  verified?: number
}
