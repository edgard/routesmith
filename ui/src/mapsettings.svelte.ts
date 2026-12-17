export const mapSettings = $state<{
  source: { scope: { account: string; version: string }; path: string } | null
}>({ source: null })
