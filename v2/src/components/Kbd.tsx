import { cn } from "@/lib/utils";

const isMac = typeof navigator !== "undefined" && /Mac/i.test(navigator.platform);
const isWindows = typeof navigator !== "undefined" && /Win/i.test(navigator.platform);

/** What each modifier is called on this platform: symbols on a Mac, "Win" on Windows, "Super" elsewhere. */
export function modifierNames(platform: "mac" | "windows" | "other"): Record<string, string> {
  if (platform === "mac") return { super: "⌘", ctrl: "⌃", alt: "⌥", shift: "⇧", enter: "↵" };
  return { super: platform === "windows" ? "Win" : "Super", ctrl: "Ctrl", alt: "Alt", shift: "Shift", enter: "Enter" };
}

const NAMES = modifierNames(isMac ? "mac" : isWindows ? "windows" : "other");

export function keyLabels(hotkey: string): string[] {
  return hotkey.split("+").map((p) => NAMES[p] ?? p.toUpperCase());
}

export function Kbd({ keys, className }: { keys: string[]; className?: string }) {
  return (
    <span className={cn("inline-flex items-center gap-1", className)}>
      {keys.map((k, i) => (
        <kbd
          key={i}
          className="inline-flex min-w-6 items-center justify-center rounded-sm border bg-muted px-1.5 py-0.5 font-mono text-xs font-medium text-foreground shadow-[0_1px_0_var(--border)]"
        >
          {k}
        </kbd>
      ))}
    </span>
  );
}

export function HotkeyKbd({ hotkey, className }: { hotkey: string; className?: string }) {
  return <Kbd keys={keyLabels(hotkey)} className={className} />;
}

export const MOD_ENTER = isMac ? ["⌘", "↵"] : ["Ctrl", "↵"];
