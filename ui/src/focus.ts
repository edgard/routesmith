// WebKit can leave the keyboard target underneath a fixed action bar.
// Reveal only the nearest edge, preserving the user's scroll position.
export function revealFocus(event: FocusEvent) {
  if (event.target instanceof HTMLElement) {
    event.target.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  }
}
