export type Binding = {
  code: string
  key: string
  ctrl: boolean
  alt: boolean
  shift: boolean
  meta: boolean
}
export type Bindings = Record<string, Binding>

type Keystroke = Pick<KeyboardEvent, 'code' | 'key' | 'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey'>

export function bindingFrom(event: Keystroke): Binding | undefined {
  const { code, key, ctrlKey: ctrl, altKey: alt, shiftKey: shift, metaKey: meta } = event
  if (!code || ['Escape', 'Tab', 'ContextMenu', 'Dead', 'Unidentified'].includes(key) ||
      /^(Control|Alt|Shift|Meta)(Left|Right)$/.test(code) || (shift && code === 'F10')) return
  if (!ctrl && !alt && !meta && ['Enter', 'Space'].includes(code)) return
  const label = code === 'Space' ? 'Space' : key.length === 1 ? key.toUpperCase() : key
  return { code, key: label, ctrl, alt, shift, meta }
}

export function sameBinding(left: Binding, right: Binding): boolean {
  return left.code === right.code && left.ctrl === right.ctrl && left.alt === right.alt &&
    left.shift === right.shift && left.meta === right.meta
}

export function bindingLabel(binding: Binding): string {
  return [binding.ctrl && 'Ctrl', binding.alt && 'Alt', binding.shift && 'Shift',
    binding.meta && 'Super', binding.code.startsWith('Numpad') ? 'Num ' + binding.code.slice(6) : binding.key].filter(Boolean).join('+')
}

export function findBoundClip(bindings: Bindings, pressed: Binding): string | undefined {
  return Object.keys(bindings).find(path => sameBinding(bindings[path], pressed))
}
