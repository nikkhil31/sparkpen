import { useEffect, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { BlurInput } from "@/components/ui/input";
import { Group, Row, Section } from "@/components/ui/group";
import { Switch } from "@/components/ui/switch";
import { HotkeyRecorder } from "@/components/HotkeyRecorder";
import { CrashPrompt } from "@/components/CrashPrompt";
import { ReportProblem } from "@/components/ReportProblem";
import {
  api,
  checkForUpdate,
  checkManualUpdate,
  installUpdate,
  openLink,
  UpdateUnavailable,
  type Settings,
  type UpdateInfo,
} from "@/lib/api";
import type { CategoryId } from "@/lib/report";
import { isLinuxInstallError } from "@/lib/updateErrors";
import { decideManual } from "@/lib/manualUpdate";
import { isWindows } from "@/lib/platform";
import { SITE_URL } from "@/onboarding/copy";

const LINUX_DOWNLOAD_URL = `${SITE_URL}/download/linux`;
// Anchor of the "Ubuntu" heading in the website's updates and uninstall page.
const LINUX_UPDATE_GUIDE_URL = `${SITE_URL}/docs/updates-uninstall#ubuntu`;

// Builds are not signed with an Apple Developer ID yet, so macOS treats each update as a new app
// and asks for the Accessibility permission again. Say so up front instead of letting the
// shortcut silently stop. Remove this once releases are signed with a stable identity.
const ACCESSIBILITY_NOTE =
  typeof navigator !== "undefined" && /Mac/.test(navigator.userAgent)
    ? " After updating, macOS may ask you to turn Accessibility back on for Sparkpen."
    : "";
const IS_LINUX = typeof navigator !== "undefined" && /Linux/.test(navigator.userAgent);
const RESTART_NOTE = IS_LINUX
  ? "Ubuntu will ask for your password to install it."
  : "Sparkpen restarts after it installs.";

export function General({
  settings,
  commit,
  onShowWelcome,
}: {
  settings: Settings;
  commit: (p: Partial<Settings>, mode?: "debounce" | "now") => Promise<string | null>;
  onShowWelcome: () => void;
}) {
  const [autostart, setAutostart] = useState(false);
  // The category the report panel opens with, or null when it is closed.
  const [reporting, setReporting] = useState<CategoryId | null>(null);
  const [hotkeyError, setHotkeyError] = useState("");
  const [update, setUpdate] = useState<UpdateInfo | null>(null);
  const [updateBusy, setUpdateBusy] = useState<"idle" | "checking" | "installing" | "installed">("idle");
  const [updatePct, setUpdatePct] = useState<number | null>(null);
  const [manualVersion, setManualVersion] = useState<string | null>(null);

  useEffect(() => {
    api
      .getAutostart()
      .then(setAutostart)
      .catch(() => {});
  }, []);

  async function copyDiagnostics() {
    try {
      const fields = await api.diagnosticsPreview();
      await navigator.clipboard.writeText(fields.map((f) => `${f.label}: ${f.value}`).join("\n"));
      toast.success("Diagnostics copied.");
    } catch {
      toast.error("Could not copy the diagnostics.");
    }
  }

  // Applied immediately rather than on a later save: a switch that silently needs a second
  // click elsewhere to take effect is a lie about what just happened.
  async function toggleAutostart(enabled: boolean) {
    setAutostart(enabled);
    try {
      await api.setAutostart(enabled);
      toast.success(enabled ? "Will start at login." : "Will not start at login.");
    } catch (e) {
      setAutostart(!enabled); // reflect what is actually true
      toast.error(String(e));
    }
  }

  // Linux: the updater cannot install a .deb, but we can still say whether a newer one exists.
  async function checkManually(unavailable: UpdateUnavailable) {
    try {
      const d = decideManual(await checkManualUpdate());
      if (d.kind === "newer") setManualVersion(d.version);
      else toast.success(d.message);
    } catch (e) {
      console.warn("manual update check failed", e);
      toast.info(unavailable.message); // the manual check failed too: keep the friendly message
    }
  }

  async function checkNow() {
    setManualVersion(null);
    setUpdateBusy("checking");
    try {
      const found = await checkForUpdate();
      setUpdate(found);
      if (!found) toast.success("Sparkpen is up to date.");
    } catch (e) {
      if (e instanceof UpdateUnavailable && e.noPlatform) await checkManually(e);
      else if (e instanceof UpdateUnavailable) toast.info(e.message);
      else toast.error(`Could not check for updates: ${String(e)}`);
    } finally {
      setUpdateBusy("idle");
    }
  }

  async function installNow() {
    setUpdateBusy("installing");
    setUpdatePct(null);
    try {
      await installUpdate(setUpdatePct);
    } catch (e) {
      setUpdateBusy("idle");
      if (isLinuxInstallError(e) && update) {
        // Cancelled password prompt or a failed dpkg: fall back to the manual download.
        setManualVersion(update.version);
        setUpdate(null);
        toast.error("The update could not be installed here. Download it instead.");
        return;
      }
      toast.error(`Update failed: ${String(e)}`);
      return;
    }
    // Installed. A failed relaunch is not a failed update, so say so and offer a retry.
    setUpdateBusy("installed");
    try {
      await api.restartApp();
    } catch {
      toast.info("Update installed. Restart Sparkpen to finish.");
    }
  }

  async function setHotkey(hotkey: string) {
    setHotkeyError("");
    const err = await commit({ hotkey }, "now");
    if (err) setHotkeyError(err); // the recorder reverts to the value Rust kept
  }

  return (
    <div className="grid gap-5">
      <CrashPrompt onReview={() => setReporting("other")} />
      <Section title="Shortcut" footer="Global: it takes the key from every app. Needs at least one modifier.">
        <Group>
          <Row label="Fix selection">
            <HotkeyRecorder value={settings.hotkey} onChange={setHotkey} error={hotkeyError} />
          </Row>
        </Group>
      </Section>

      <Section title="Startup" footer="The shortcut only works while Sparkpen is running.">
        <Group>
          <Row label={<label htmlFor="autostart">Open at login</label>}>
            <Switch id="autostart" checked={autostart} onCheckedChange={toggleAutostart} />
          </Row>
        </Group>
      </Section>

      <Section title="Limits" footer="Clamped to 5–120 seconds and 100–20,000 characters.">
        <Group>
          <Row label={<label htmlFor="timeout">Give up after</label>}>
            <span className="flex items-center gap-2 text-xs text-muted-foreground">
              <BlurInput
                id="timeout"
                type="number"
                min={5}
                max={120}
                value={settings.timeout_secs}
                onCommit={(v) => commit({ timeout_secs: Number(v) }, "now")}
                className="h-7 w-16 text-right text-xs"
              />
              sec
            </span>
          </Row>
          <Row label={<label htmlFor="maxchars">Longest selection</label>}>
            <span className="flex items-center gap-2 text-xs text-muted-foreground">
              <BlurInput
                id="maxchars"
                type="number"
                min={100}
                max={20000}
                value={settings.max_chars}
                onCommit={(v) => commit({ max_chars: Number(v) }, "now")}
                className="h-7 w-20 text-right text-xs"
              />
              chars
            </span>
          </Row>
        </Group>
      </Section>

      <Section
        title="Privacy"
        footer="Sparkpen sends no crash reports or usage data. Diagnostics never have your text."
      >
        <Group>
          <Row label="Diagnostics">
            <Button size="sm" variant="outline" onClick={copyDiagnostics}>
              Copy diagnostics
            </Button>
          </Row>
        </Group>
      </Section>

      <Section
        title="Welcome"
        footer="Walks through your API key, permissions and your hotkey again. Nothing you set up is changed until you change it."
      >
        <Group>
          <Row label="Setup guide">
            <Button size="sm" variant="outline" onClick={onShowWelcome}>
              Show welcome again
            </Button>
          </Row>
        </Group>
      </Section>

      <Section
        title="About"
        footer={
          update ? (
            updateBusy === "installed" ? (
              `Version ${update.version} is installed. Restart Sparkpen to use it.${ACCESSIBILITY_NOTE}`
            ) : (
              `Version ${update.version} is available. ${RESTART_NOTE}${ACCESSIBILITY_NOTE}`
            )
          ) : manualVersion ? (
            <>
              {isWindows() ? (
                <>
                  Version {manualVersion} is available. Download the new installer from the Sparkpen website and run it.
                </>
              ) : (
                <>
                  Version {manualVersion} is available. Install it with the same command as before: see the{" "}
                  <button
                    type="button"
                    className="cursor-pointer text-primary hover:underline"
                    onClick={() => void openLink(LINUX_UPDATE_GUIDE_URL).catch(() => {})}
                  >
                    Ubuntu guide
                  </button>
                  .
                </>
              )}
            </>
          ) : (
            "Updates are checked only when you press the button."
          )
        }
      >
        <Group>
          <Row label="Version">
            <span className="text-muted-foreground">{__APP_VERSION__}</span>
          </Row>
          <Row label="Updates">
            {update ? (
              updateBusy === "installed" ? (
                <Button size="sm" onClick={() => void api.restartApp().catch(() => {})}>
                  Restart now
                </Button>
              ) : (
                <Button size="sm" disabled={updateBusy !== "idle"} onClick={installNow}>
                  {updateBusy === "installing"
                    ? updatePct === null
                      ? "Installing…"
                      : `Installing ${updatePct}%`
                    : `Update to ${update.version}`}
                </Button>
              )
            ) : manualVersion ? (
              <Button
                size="sm"
                onClick={() =>
                  void openLink(isWindows() ? SITE_URL : LINUX_DOWNLOAD_URL).catch((e) => toast.error(String(e)))
                }
              >
                Download
              </Button>
            ) : (
              <Button size="sm" variant="outline" disabled={updateBusy !== "idle"} onClick={checkNow}>
                {updateBusy === "checking" ? "Checking…" : "Check for updates"}
              </Button>
            )}
          </Row>
        </Group>
      </Section>

      <Section title="Problems" footer="Opens a GitHub issue or an email. You see and choose everything it includes.">
        {reporting ? (
          <ReportProblem key={reporting} initialCategory={reporting} onClose={() => setReporting(null)} />
        ) : (
          <Group>
            <Row label="Something not working?">
              <Button size="sm" variant="outline" onClick={() => setReporting("shortcut")}>
                Report a problem
              </Button>
            </Row>
          </Group>
        )}
      </Section>
    </div>
  );
}
