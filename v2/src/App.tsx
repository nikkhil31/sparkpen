import { useCallback, useEffect, useRef, useState } from "react";
import { Toaster } from "sonner";
import { House, SlidersHorizontal, Sparkles } from "lucide-react";
import { ToolbarTabs, type Tab } from "@/components/ToolbarTabs";
import { SaveIndicator } from "@/components/SaveIndicator";
import { Home } from "@/sections/Home";
import { AISection } from "@/sections/AI";
import { General } from "@/sections/General";
import { useSettings } from "@/hooks/useSettings";
import { useAppStatus } from "@/hooks/useAppStatus";
import { useChrome } from "@/hooks/useChrome";
import { useMotion } from "@/hooks/useMotion";
import { onEvent, setWindowTitle } from "@/lib/api";
import { Onboarding } from "@/onboarding/Onboarding";
import { useOnboarding } from "@/onboarding/useOnboarding";

const TABS: Tab<TabId>[] = [
  { id: "home", label: "Home", icon: House },
  { id: "ai", label: "AI", icon: Sparkles },
  { id: "general", label: "General", icon: SlidersHorizontal },
];
type TabId = "home" | "ai" | "general";
const TAB_KEY = "fg.tab";

function initialTab(): TabId {
  try {
    const t = localStorage.getItem(TAB_KEY);
    if (t && TABS.some((x) => x.id === t)) return t as TabId;
  } catch {
    /* storage can be blocked; the last pane is a convenience only */
  }
  return "home";
}

export default function App() {
  useMotion();
  const chrome = useChrome();
  const { settings, saveState, error, commit } = useSettings();
  const { status, refresh: refreshStatus } = useAppStatus();
  const [tab, setTab] = useState<TabId>(initialTab);
  const [working, setWorking] = useState(false);
  const [runSignal, setRunSignal] = useState(0);
  const [hotkeySignal, setHotkeySignal] = useState(0);
  const onboarding = useOnboarding(status?.accessibility);
  const welcome = onboarding.active;

  const title = welcome ? "Welcome" : TABS.find((t) => t.id === tab)!.label;
  useEffect(() => {
    // The pane name is the window title (Mission Control, Window menu, screen readers).
    setWindowTitle(`${title} — Sparkpen`);
    try {
      localStorage.setItem(TAB_KEY, tab);
    } catch {
      /* ignore */
    }
  }, [tab, title]);

  // The event handler below is registered once, so it reads the flag through a ref.
  const welcomeRef = useRef(false);
  welcomeRef.current = welcome;

  // The working state pauses decorative motion elsewhere.
  useEffect(() => {
    document.documentElement.toggleAttribute("data-working", working);
  }, [working]);

  // The global hotkey pressed while this window is focused: Rust skips the real fix and tells
  // us, so the playground runs instead.
  useEffect(() => {
    let off: (() => void) | undefined;
    onEvent("hotkey-in-settings", () => {
      // During the welcome flow the practice box is the safe place; otherwise the playground.
      if (welcomeRef.current) return setHotkeySignal((n) => n + 1);
      setTab("home");
      setRunSignal((n) => n + 1);
    }).then((f) => (off = f));
    return () => off?.();
  }, []);

  // SPARKPEN_TEST_CRASH=frontend: Rust asks the window to throw, to prove error capture end to end.
  useEffect(() => {
    let off: (() => void) | undefined;
    void onEvent("test-throw", () => {
      window.setTimeout(() => {
        throw new Error("SPARKPEN_TEST_CRASH frontend");
      }, 0);
    }).then((f) => (off = f));
    return () => off?.();
  }, []);

  // ⌘1–⌘3 (Ctrl on Linux/Windows) jump between panes, like a native Settings window.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (welcomeRef.current) return; // no panes to jump between during the welcome flow
      if (!(e.metaKey || e.ctrlKey) || e.altKey || e.shiftKey) return;
      const i = Number(e.key) - 1;
      if (Number.isInteger(i) && i >= 0 && i < TABS.length) {
        e.preventDefault();
        setTab(TABS[i].id);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const go = useCallback((d: "ai" | "general") => setTab(d), []);
  const onWorking = useCallback((w: boolean) => setWorking(w), []);

  const mac = chrome?.overlay_titlebar === true;

  if (!settings || onboarding.loading) {
    return (
      <div className="p-6 text-muted-foreground" role="status">
        Loading…
      </div>
    );
  }

  if (welcome) {
    return (
      <div className="flex h-screen flex-col">
        {/* The native title bar is an overlay on macOS: this strip is the draggable title. */}
        <div data-tauri-drag-region className={mac ? "flex h-7 shrink-0 items-center justify-center" : "h-2 shrink-0"}>
          {mac && (
            <span data-tauri-drag-region className="pointer-events-none text-[13px] font-semibold">
              Welcome
            </span>
          )}
        </div>
        <Onboarding
          ctl={onboarding}
          settings={settings}
          commit={commit}
          status={status}
          hotkeySignal={hotkeySignal}
          onChanged={refreshStatus}
        />
        <Toaster position="bottom-center" />
      </div>
    );
  }

  return (
    <div className="flex h-screen flex-col">
      <header className="shrink-0 border-b border-separator bg-toolbar">
        {/* On macOS the native title bar is an overlay: this strip is the draggable title. */}
        <div
          data-tauri-drag-region
          className={mac ? "relative flex h-7 items-center justify-center" : "flex h-5 items-center justify-end px-3"}
        >
          {mac && (
            <span data-tauri-drag-region className="pointer-events-none text-[13px] font-semibold">
              {title}
            </span>
          )}
          <div className={mac ? "absolute right-3 top-1/2 -translate-y-1/2" : ""}>
            <SaveIndicator state={saveState} error={error} />
          </div>
        </div>
        <div className="px-3 pb-1.5 pt-0.5">
          <ToolbarTabs tabs={TABS} value={tab} onChange={setTab} />
        </div>
      </header>

      <main className="min-h-0 flex-1 overflow-y-auto px-4 pb-6 pt-4">
        <div role="tabpanel" id={`panel-${tab}`} aria-labelledby={`tab-${tab}`} className="fade-in">
          {tab === "home" && (
            <Home
              settings={settings}
              status={status}
              commit={commit}
              go={go}
              runSignal={runSignal}
              onWorking={onWorking}
            />
          )}
          {tab === "ai" && <AISection settings={settings} commit={commit} refreshStatus={refreshStatus} />}
          {tab === "general" && <General settings={settings} commit={commit} onShowWelcome={onboarding.restart} />}
        </div>
      </main>
      <Toaster position="bottom-center" />
    </div>
  );
}
