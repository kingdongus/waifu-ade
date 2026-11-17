import { existsSync, statSync } from "node:fs";
import { resolve, join } from "node:path";
import { spawnSync } from "node:child_process";
import { fileRef } from "./file-refs.ts";
import { readSpawn } from "./store.ts";
import { home } from "./paths.ts";
export function examineTarget(terminal: string, spawn: string, reference: string) {
  if (terminal.includes("/")) throw new Error("Remote files cannot be opened on this Mac.");
  const session = readSpawn(terminal);
  if (!session || session.spawn !== spawn)
    throw new Error("This companion session has changed. Reopen the reference from its current chat.");
  const ref = fileRef(reference);
  if (!ref) throw new Error("Not a local file reference.");
  const path = resolve(session.cwd, ref.path.startsWith("~/") ? join(home(), ref.path.slice(2)) : ref.path);
  let stat;
  try {
    stat = statSync(path);
  } catch {
    throw new Error(`File not found: ${path}`);
  }
  if (!stat.isFile() && !stat.isDirectory()) throw new Error("This reference is not a regular file or folder.");
  return { ...ref, path, directory: stat.isDirectory() };
}
export function examineCommand(
  target: ReturnType<typeof examineTarget>,
  mode: string,
  exists = existsSync,
): { command: string; args: string[]; notice: string } {
  if (mode !== "open" && mode !== "reveal") throw new Error("Choose open or reveal.");
  if (mode === "reveal" || target.directory) return { command: "/usr/bin/open", args: ["-R", target.path], notice: "Revealed in Finder" };
  const editors = [
    ["Visual Studio Code.app/Contents/Resources/app/bin/code", "VS Code"],
    ["Cursor.app/Contents/Resources/app/bin/cursor", "Cursor"],
  ];
  for (const [app, name] of editors)
    for (const root of ["/Applications", join(home(), "Applications")]) {
      const command = join(root, app);
      if (exists(command))
        return {
          command,
          args: ["--goto", `${target.path}${target.line ? `:${target.line}:${target.column ?? 1}` : ""}`],
          notice: `Opened in ${name}`,
        };
    }
  // -t explicitly opens as text, even if a reference names an executable.
  return {
    command: "/usr/bin/open",
    args: ["-t", target.path],
    notice: target.line
      ? `Opened as text · line ${target.line} (line navigation needs VS Code or Cursor)`
      : "Opened in default text editor",
  };
}
export function examine(terminal: string, spawn: string, reference: string, mode: string) {
  const target = examineTarget(terminal, spawn, reference),
    request = examineCommand(target, mode);
  const result = spawnSync(request.command, request.args, { encoding: "utf8", timeout: 10000 });
  if (result.error || result.status !== 0) throw new Error(result.error?.message || result.stderr?.trim() || "Could not open this file.");
  return { notice: request.notice, path: target.path };
}
