import { describe, expect, it } from 'vitest'
import { homeTags, platformName } from '@/api/platforms'

describe('home cards', () => {
  it('are the three stock cards, in order, for the stock tag list', () => {
    expect(homeTags(['GB', 'GBC', 'GBA', 'GBAV'])).toEqual(['GB', 'GBC', 'GBA'])
    expect(homeTags(['GBA', 'GBAV', 'GB', 'GBC'])).toEqual(['GB', 'GBC', 'GBA'])
  })

  it('stay the three stock cards when the tag list is empty', () => {
    expect(homeTags([])).toEqual(['GB', 'GBC', 'GBA'])
  })

  it('put a Super Nintendo card after them when the server lists SNES', () => {
    expect(homeTags(['GB', 'GBC', 'GBA', 'GBAV', 'SNES'])).toEqual(['GB', 'GBC', 'GBA', 'SNES'])
    expect(homeTags(['SNES', 'GB', 'GBC', 'GBA', 'GBAV', 'SNES'])).toEqual(['GB', 'GBC', 'GBA', 'SNES'])
  })

  it('name the SNES folder', () => {
    expect(platformName('SNES')).toBe('Super Nintendo')
    expect(platformName('GBA')).toBe('Game Boy Advance')
  })
})
