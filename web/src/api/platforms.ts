import type { LocationQueryRaw } from 'vue-router'

export const PLATFORM_TAGS = ['GB', 'GBC', 'GBA', 'GBAV'] as const

export const PLATFORM_NAMES: Record<string, string> = {
  GBA: 'Game Boy Advance',
  GBAV: 'Game Boy Advance Video',
  GB: 'Game Boy',
  GBC: 'Game Boy Color',
  SNES: 'Super Nintendo',
}

export const HOME_TAGS = ['GB', 'GBC', 'GBA'] as const

export const VIDEO_TAG = 'GBAV'
export const VIDEO_HOME = 'GBA'

// The dashboard's cards: the three stock ones always, in their order, then any other folder the server lists
// (a SNES build lists SNES). The video folder lives under GBA, so it never gets a card of its own.
export function homeTags(served: readonly string[]): string[] {
  const home: readonly string[] = HOME_TAGS
  const extra = served.filter((tag, i) => tag !== VIDEO_TAG && !home.includes(tag) && served.indexOf(tag) === i)
  return [...home, ...extra]
}

export function platformRoute(tag: string, query: LocationQueryRaw = {}) {
  return tag === VIDEO_TAG
    ? { name: 'platform-video', params: { tag: VIDEO_HOME }, query }
    : { name: 'platform', params: { tag }, query }
}

export function biosFile(tag: string): string {
  return `${tag.toLowerCase()}_bios.bin`
}

export function platformIcon(tag: string): string {
  return `/platforms/${tag}.svg`
}

export function platformName(tag: string): string {
  return PLATFORM_NAMES[tag] ?? tag
}
