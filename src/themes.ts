export const themes = [
  ['catppuccin', 'Catppuccin Mocha'], ['nord', 'Nord'], ['dracula', 'Dracula'],
  ['gruvbox', 'Gruvbox Dark'], ['tokyo', 'Tokyo Night'], ['onedark', 'One Dark'],
  ['solarized', 'Solarized Dark'], ['everforest', 'Everforest'],
  ['rosepine', 'Rosé Pine'], ['breeze', 'Breeze Dark'],
] as const
export type Theme = (typeof themes)[number][0]

export function storedTheme(value: string | null): Theme {
  return themes.find(([id]) => id === value)?.[0] ?? 'catppuccin'
}
