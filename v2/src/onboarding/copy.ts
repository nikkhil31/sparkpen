// Every word of the welcome flow lives here, so renaming the app or editing copy is one
// file. Nothing else in src/onboarding hard-codes the app name.

export const APP_NAME = "Sparkpen";

// Where the website and legal pages live. Shipped apps keep these links, so keep the paths.
export const SITE_URL = "https://sparkpen.app";
export const PRIVACY_URL = `${SITE_URL}/privacy`;
export const TERMS_URL = `${SITE_URL}/terms`;
export const TRAY_GUIDE_URL = `${SITE_URL}/docs/install-linux#no-tray-icon`;
export const LINUX_GUIDE_URL = `${SITE_URL}/docs/install-linux#1-check-your-system`;

export const COPY = {
  welcome: {
    title: "Fix your writing, anywhere.",
    lead: "Select text in any app, press a hotkey, and it is replaced in place with a grammar-corrected version.",
    before: "Me and him goes",
    after: "He and I went",
    rest: " to the store yesterday.",
    note: "Works in Mail, Slack, your browser, and any other app with a text box. Setup takes about a minute.",
    start: "Get started",
    waylandTitle: "This desktop is not supported yet",
    waylandBody:
      "You are on Wayland, which does not let Sparkpen copy and paste for you in most apps. Sparkpen needs an X11 session: log out and, if your sign-in screen offers it, pick Ubuntu on Xorg (or an X11 desktop such as Xfce), then start Sparkpen again.",
    waylandGuide: "Read the Linux guide",
  },
  provider: {
    title: "Add your API key",
    lead: `${APP_NAME} fixes text with your own AI provider key. You can change this any time in the AI tab.`,
    ownTitle: "Your API key",
    ownHint: "Stored in your system keychain, never in a file.",
    keySaved: "Key saved.",
    legalBefore: "By continuing you agree to the ",
    privacy: "Privacy Policy",
    and: " and ",
    terms: "Terms",
    skip: "Skip for now",
  },
  permission: {
    title: "Allow Accessibility access",
    lead: `macOS requires this so ${APP_NAME} can copy your selected text and paste the fix back. It only acts when you press the hotkey.`,
    open: "Open System Settings",
    waiting: "Not allowed yet. Checking every second.",
    stepsOpen:
      "Click Open System Settings below. macOS may show a dialog first: choose Open System Settings in it (or close it), then find Accessibility under Privacy & Security.",
    stepsBack: "Come back here. This page updates by itself.",
    restartTitle: "One more thing: restart",
    restartLead: `You allowed Accessibility. macOS only applies it to apps that start after the change, so ${APP_NAME} needs to restart once.`,
    restartPill: "Allowed. Restart to finish.",
    restartNext: "This window comes back on the next step, so you do not start over.",
    restartButton: `Restart ${APP_NAME}`,
    grantedTitle: "Accessibility is on",
    grantedLead: `${APP_NAME} can now copy your selection and paste the fix back.`,
    grantedNote: `Nothing is read in the background. ${APP_NAME} only looks at text when you press the hotkey.`,
    revoke: "You can turn this off any time in System Settings, under Privacy & Security, then Accessibility.",
    staleAfterMs: 25000,
  },
  hotkey: {
    title: "Choose your hotkey",
    lead: "Select text in any app, then press this combination to fix it.",
    change: "Change shortcut",
    free: "No common system or browser shortcut uses this.",
    hint: "Prefer something else? Press Change shortcut, then the keys you want. If another app already owns the combination, we will tell you.",
    clash: "This may clash.",
    useAnyway: "Use anyway",
  },
  try: {
    title: "Try it for real",
    lead: "Leave this window and fix a sentence in another app.",
    s1: "Open any app with text: Notes, Mail, or a browser.",
    s2: "Type or select a sentence with a mistake.",
    s3: "Press the hotkey:",
    waitingTitle: "Waiting for your first fix…",
    waitingHint: "This screen moves on by itself when it works.",
    fallbackBefore: "Cannot try it right now? ",
    fallbackLink: "Use the practice box instead",
    fallbackAfter: ". It works without any permission.",
    skip: "Skip this step",
    doneTitle: "Nice. That was your first fix.",
    doneLead: "It worked in another app, exactly as it will every day.",
    practiceTitle: "Practice box",
    practiceLead: "No permission needed. Fix a sentence right here to see how it works.",
    practiceLabel: "Type or paste something with a mistake",
    practiceSample: "Me and him goes to the store yesterday.",
    practiceFix: "Fix it",
    practiceNote:
      "This box is only a preview. It does not use your clipboard or touch other apps, and it does not count as your first real fix.",
    backToReal: "Back to real try",
  },
  finish: {
    title: "You are all set.",
    lead: "Three things to know before you start.",
    trayTitle: "It lives in your menu bar",
    trayHint:
      "Click the star to open settings or quit. No star? Open Sparkpen again from Applications to show settings.",
    trayTitleWindows: "It lives in your taskbar's tray",
    trayHintWindows:
      "Click the star to open settings or quit. Not there? Click the ^ arrow next to the clock, or open Sparkpen from the Start menu to show settings.",
    trayTitleLinux: "It lives in your system tray",
    trayHintLinux:
      "Click the star to open settings or quit. No star? Open Sparkpen from your applications menu again to show settings.",
    loginTitle: "Open at login",
    loginHint: `Start ${APP_NAME} when you sign in to your computer.`,
    again: "Want to see this again? General, then Show welcome again.",
    done: "Done",
  },
  common: {
    skipSetup: "Skip setup",
    back: "Back",
    continue: "Continue",
  },
} as const;

/** Shown when the Accessibility switch stays "missing" for a while, usually a stale entry. */
export function staleHint(app: string): string {
  return `Already switched on for ${app}? macOS sometimes keeps an old entry after an update. In the list, select ${app} and click the minus (–) button to remove it (you may be asked for your password). Then click plus (+), choose ${app} from Applications, and turn it on.`;
}

/** The tray wording differs: macOS has a menu bar, Linux a system tray, Windows a tray behind the ^ arrow. */
export function trayCopy(platform: string | undefined): { title: string; hint: string } {
  const c = COPY.finish;
  if (platform === "linux") return { title: c.trayTitleLinux, hint: c.trayHintLinux };
  if (platform === "windows") return { title: c.trayTitleWindows, hint: c.trayHintWindows };
  return { title: c.trayTitle, hint: c.trayHint };
}

/**
 * Combinations other apps are known to use, as `ctrl`/`alt`/`shift`/`super` + key in the
 * settings-file format, sorted modifiers. A heuristic only: every app can define its own.
 */
const CLASHES: Record<string, string> = {
  "shift+super+g": "Finder uses ⌘⇧G for Go to Folder, and many browsers use it for Find Previous.",
  "super+g": "⌘G is Find Next in most apps.",
  "shift+super+t": "⌘⇧T reopens a closed tab in browsers.",
  "shift+super+n": "⌘⇧N opens a new private window or folder in many apps.",
  "super+space": "⌘Space is Spotlight.",
  "alt+super+esc": "⌥⌘Esc is Force Quit.",
  "ctrl+space": "⌃Space switches the input source.",
  "alt+ctrl+delete": "Ctrl+Alt+Delete is reserved by the system.",
  "alt+ctrl+t": "Ctrl+Alt+T opens a terminal on many Linux desktops.",
};

const MOD_ORDER = ["alt", "ctrl", "shift", "super"];

/** Windows keeps most Win-key combinations for itself (Win+G is the Xbox Game Bar, Win+L locks, Win+V is clipboard history…). */
const WINDOWS_WIN_KEY =
  "Windows reserves most Win-key combinations (Win+G opens the Xbox Game Bar, Win+L locks the PC), and the shortcut may not register. Ctrl+Alt+Shift is safer.";

/**
 * A known clash for this hotkey, or null. Same combination in any order and spelling. The table
 * is written for macOS keys, so on Windows only the Win-key warning and the shell's own
 * Ctrl+Alt+Delete apply.
 */
export function knownClash(hotkey: string, platform?: string): string | null {
  const parts = hotkey
    .toLowerCase()
    .split("+")
    .map((p) => p.trim())
    .filter(Boolean);
  if (parts.length === 0) return null;
  const key = parts[parts.length - 1];
  const mods = parts
    .slice(0, -1)
    .map((m) =>
      m === "cmd" || m === "meta" || m === "command" || m === "win"
        ? "super"
        : m === "control"
          ? "ctrl"
          : m === "option"
            ? "alt"
            : m,
    )
    .sort((a, b) => MOD_ORDER.indexOf(a) - MOD_ORDER.indexOf(b));
  const combo = [...mods, key].join("+");
  if (platform === "windows") {
    if (mods.includes("super")) return WINDOWS_WIN_KEY;
    return combo === "alt+ctrl+delete" ? CLASHES[combo] : null;
  }
  return CLASHES[combo] ?? null;
}
