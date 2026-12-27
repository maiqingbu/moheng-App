export function hasKernelStateManageCall(source) {
  const code = source.replace(/^\s*\/\/.*$/gm, '')
  if (/\bmanage\s*\(\s*KernelState\s*::\s*(?:new|with_[A-Za-z0-9_]+)\s*\(/s.test(code)) return true
  const bindings = code.matchAll(/\blet\s+([A-Za-z_]\w*)\s*=\s*KernelState\s*::\s*(?:new|with_[A-Za-z0-9_]+)\s*\([^;]*;/gs)
  for (const binding of bindings) {
    const registeredAfterBinding = new RegExp(`\\bmanage\\s*\\(\\s*${binding[1]}\\s*\\)`)
    if (registeredAfterBinding.test(code.slice(binding.index + binding[0].length))) return true
  }
  return false
}
