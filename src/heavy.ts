// Which commands go through the memory gate, and how a session's shell runs them. No imports: the
// OpenCode plugin, which must stay independent of the CLI, uses it too.

/** Commands that can need gigabytes: type-checks, test runners, builds, type-aware lints. */
const HEAVY = [
  /(^|[\s;&|(/])tsc(\s|$)(?!.*(--version|-v\b|--help|-h\b))/,
  /(^|[\s;&|(/])(vitest|jest|mocha|eslint)(\s|$)/,
  /(^|[\s;&|(/])playwright\s+test/,
  /(^|[\s;&|(/])(next|vite|nuxt|astro|turbo)\s+build/,
  /(^|[\s;&|(])(pnpm|npm|yarn|bun)\s+(run\s+)?(test|build|lint|check|type-?check|typecheck|tsc|vitest|jest)([:\s]|$)/,
  /(^|[\s;&|(])(npx|pnpx|bunx)\s+(tsc|vitest|jest|eslint|playwright)(\s|$)/,
  /(^|[\s;&|(])cargo\s+(build|test|clippy|check|nextest)(\s|$)/,
];

/** The command with its quoted text left out: words in a message or a title (`git commit -m "fix cargo test"`) run nothing. */
function unquoted(command: string): string {
  return command.replace(/'[^']*'|"(?:\\.|[^"\\])*"/g, "''");
}

export function isHeavy(command: string): boolean {
  const words = unquoted(command);
  return HEAVY.some((r) => r.test(words));
}

/**
 * The command a session's shell runs instead: the gate first, then the command as written. `waifu` is the
 * checkout's own launcher, named by its path (another on PATH may not know the gate), and the two are joined
 * with `;`: the command runs whatever becomes of the gate.
 */
export function gated(command: string, waifu: string, id?: string): string | undefined {
  if (!isHeavy(command) || /(^|[\s;&|(/])waifu\s+(gate|run)\b/.test(unquoted(command))) return undefined;
  return `${waifu} gate${id ? ` ${id}` : ""}; ${command}`;
}
