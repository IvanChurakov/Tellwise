export type Params = Record<string, string | number>

const PARAM = /\{(\w+)\}/g

/** Replaces `{name}` with params[name]; unknown names stay as written. */
export function format(template: string, params?: Params): string {
  if (!params) return template
  return template.replace(PARAM, (whole, name: string) => (name in params ? String(params[name]) : whole))
}

/** Sorted parameter names used in a template. */
export function placeholders(template: string): string[] {
  return [...template.matchAll(PARAM)].map((m) => m[1]).sort()
}
