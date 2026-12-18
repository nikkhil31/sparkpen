// Turns the updater plugin's raw errors into messages a person can act on. Returns null for
// anything unrecognised, so a real failure (offline, a bad signature) still shows its detail.

/** The manifest has no entry for this OS or architecture (Linux installs have no update bundle). */
const NO_PLATFORM = /fallback platforms|platform .*(not found|unsupported)|target .*not found/i;

/**
 * The server answered, but there is no manifest to read: nothing has been published yet, or it
 * was removed. GitHub answers a missing file with HTTP 404, which the updater reports as "Could
 * not fetch a valid release JSON from the remote".
 */
const NO_RELEASE = /valid release json|release json|NoSuchKey/i;

export function isNoPlatformError(e: unknown): boolean {
  return NO_PLATFORM.test(e instanceof Error ? e.message : String(e));
}

export function friendlyUpdateError(e: unknown): string | null {
  const text = e instanceof Error ? e.message : String(e);
  if (NO_PLATFORM.test(text)) {
    return "Automatic updates are not available on this system. Download the latest version from the Sparkpen website.";
  }
  if (NO_RELEASE.test(text)) {
    return "No update has been published yet. Try again later.";
  }
  return null;
}

/** The Linux updater installs the .deb with pkexec; a cancelled prompt or a failed dpkg lands here. */
const LINUX_INSTALL = /Authentication failed or was cancelled|Failed to install (\.deb )?package/i;

export function isLinuxInstallError(e: unknown): boolean {
  return LINUX_INSTALL.test(e instanceof Error ? e.message : String(e));
}
