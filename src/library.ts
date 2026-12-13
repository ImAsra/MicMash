export type Clip = { path: string; title: string }

export function filterClips(clips: Clip[], query: string): Clip[] {
  const tokens = query.trim().toLowerCase().split(/\s+/).filter(Boolean)
  return clips.filter(clip => tokens.every(token => clip.title.toLowerCase().includes(token)))
}

export function clipFormat(path: string): string {
  return path.slice(path.lastIndexOf('.') + 1).toUpperCase()
}
