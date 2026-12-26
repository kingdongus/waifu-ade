/**
 * Puts the environment back in place. Assigning a new object to `process.env` leaves child
 * processes with the old environment on some Node releases (24.24 on Linux), so a later test's
 * children would see an earlier test's deleted folders.
 */
export function restoreEnv(saved: NodeJS.ProcessEnv): void {
  for (const key of Object.keys(process.env)) if (!(key in saved)) delete process.env[key];
  Object.assign(process.env, saved);
}
