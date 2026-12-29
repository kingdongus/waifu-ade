/** This parser never accesses the filesystem or runs text. */
export interface FileRef {
  path: string;
  line?: number;
  column?: number;
  label: string;
}
export function fileRef(value: string): FileRef | null {
  let path = value.trim().replace(/^<|>$/g, "");
  if (!path || path.length > 4096 || /[\x00-\x1f]/.test(path)) return null;
  if (/^file:\/\//i.test(path)) {
    // Only local file URLs, not a remote host or an arbitrary URI scheme.
    path = path.replace(/^file:\/\/(?:localhost)?(?=\/)/i, "");
    if (/^file:/i.test(path)) return null;
    try {
      path = decodeURIComponent(path);
    } catch {
      return null;
    }
  }
  const location = path.match(/(?::(\d+)(?::(\d+))?|#L(\d+)(?:C(\d+))?)(?:-L?\d+)?$/);
  const line = location ? Number(location[1] ?? location[3]) : undefined;
  const column = location && (location[2] ?? location[4]) ? Number(location[2] ?? location[4]) : undefined;
  if (location) path = path.slice(0, location.index);
  if (/^[a-z][a-z0-9+.-]*:/i.test(path) || path.includes("://")) return null;
  if (!path || /[?#]/.test(path) || line === 0 || (line && !Number.isSafeInteger(line)) || (column && !Number.isSafeInteger(column)))
    return null;
  if (!path.includes("/") && !/^(?:[\w .-]+\.[a-zA-Z0-9]{1,15}|Dockerfile|Makefile|\.[\w.-]+|AGENTS\.md)$/.test(path)) return null;
  return {
    path,
    ...(line ? { line } : {}),
    ...(column ? { column } : {}),
    label: path + (line ? `:${line}${column ? `:${column}` : ""}` : ""),
  };
}
export function fileReferences(raw: string): FileRef[] {
  const refs: FileRef[] = [],
    seen = new Set<string>();
  const extensions =
    /\.(?:[cm]?[jt]sx?|json|ya?ml|toml|md|markdown|txt|py|rs|go|css|scss|html?|xml|c|cc|cpp|h|hpp|java|kt|swift|sh|bash|zsh|sql|vue|svelte|lock|png|jpe?g|gif|svg|webp|pdf|csv|log|ipynb|rb|exs?|php|r|cs|fs|clj|dart|proto|ini|cfg|conf)$/i;
  const add = (value: string, explicit = false) => {
    const ref = fileRef(value);
    const path = ref?.path ?? "",
      basename = path.split("/").at(-1) ?? "";
    const plausible =
      explicit ||
      extensions.test(basename) ||
      /^(?:Dockerfile|Makefile|\.[\w.-]+)$/.test(basename) ||
      /^(?:\/|~\/|\.\.?\/)/.test(path) ||
      path.endsWith("/");
    if (ref && plausible && !seen.has(ref.label) && refs.length < 30) {
      seen.add(ref.label);
      refs.push(ref);
    }
  };
  // Fenced examples are literal code, not navigation targets.
  let text = raw.slice(0, 200000).replace(/^\s*(`{3,}|~{3,})[^\n]*\n[\s\S]*?^\s*\1[^\n]*$/gm, "");
  text = text.replace(/(?<!!)\[[^\]]+\]\((<[^>]+>|[^\s)]+)(?:\s+"[^"]*")?\)/g, (_all, target) => {
    // Only Markdown destinations are URL-encoded. fileRef handles file:// itself.
    const path = target.replace(/^<|>$/g, "");
    try {
      if (/^file:\/\//i.test(path)) add(path, true);
      else {
        const decoded = decodeURIComponent(path);
        if (!decoded.startsWith("//") && !decoded.includes("://") && !/[\x00-\x1f\x7f]/.test(decoded)) add(decoded, true);
      }
    } catch {
      // Ignore malformed percent escapes.
    }
    return " ";
  });
  text = text.replace(/`([^`\n]+)`/g, (_all, value) => {
    add(value);
    return " ";
  });
  text = text.replace(/(?:https?:\/\/|\w+:\/\/)[^\s]+/g, " ");
  for (const match of text.matchAll(
    /(?:^|[\s(])((?:~\/|\/|\.\.?\/)?[\w.@-]+(?:\/[\w.@-]+)*(?::\d+(?::\d+)?|#L\d+(?:C\d+)?)?)(?=$|[\s).,;!?])/g,
  ))
    add(match[1].replace(/\.$/, ""));
  return refs;
}
