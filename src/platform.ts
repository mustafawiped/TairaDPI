// Set by the Tauri CLI while it builds the page ("windows", "linux", ...). Plain `vite` and the
// tests leave it unset, which keeps the Windows wording.
export const linux = import.meta.env.TAURI_ENV_PLATFORM === 'linux';
