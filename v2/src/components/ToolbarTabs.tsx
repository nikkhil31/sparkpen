import { useRef } from "react";
import type { LucideIcon } from "lucide-react";
import { cn } from "@/lib/utils";

export interface Tab<T extends string> {
  id: T;
  label: string;
  icon: LucideIcon;
}

/**
 * macOS-style toolbar tabs: icon above label, one pane per tab (the window title names the
 * pane). role=tablist with a roving tabindex and ←/→/Home/End.
 */
export function ToolbarTabs<T extends string>({
  tabs,
  value,
  onChange,
}: {
  tabs: Tab<T>[];
  value: T;
  onChange: (t: T) => void;
}) {
  const refs = useRef<Record<string, HTMLButtonElement | null>>({});

  function onKeyDown(e: React.KeyboardEvent) {
    const i = tabs.findIndex((t) => t.id === value);
    let next = i;
    if (e.key === "ArrowRight") next = (i + 1) % tabs.length;
    else if (e.key === "ArrowLeft") next = (i - 1 + tabs.length) % tabs.length;
    else if (e.key === "Home") next = 0;
    else if (e.key === "End") next = tabs.length - 1;
    else return;
    e.preventDefault();
    onChange(tabs[next].id);
    refs.current[tabs[next].id]?.focus();
  }

  return (
    // Roving tabindex: the tabs are the focusable elements; the tablist only relays arrow keys.
    // eslint-disable-next-line jsx-a11y/interactive-supports-focus
    <div role="tablist" aria-label="Settings sections" onKeyDown={onKeyDown} className="flex justify-center gap-1">
      {tabs.map(({ id, label, icon: Icon }) => (
        <button
          key={id}
          ref={(el) => {
            refs.current[id] = el;
          }}
          role="tab"
          id={`tab-${id}`}
          aria-selected={value === id}
          aria-controls={`panel-${id}`}
          tabIndex={value === id ? 0 : -1}
          onClick={() => onChange(id)}
          className={cn(
            "flex w-[76px] cursor-pointer flex-col items-center gap-0.5 rounded-lg px-1 pb-1 pt-1.5 text-[11px] font-medium transition-colors duration-[180ms]",
            value === id ? "bg-tab-on text-primary" : "text-muted-foreground hover:text-foreground",
          )}
        >
          <Icon className="size-[22px]" strokeWidth={1.8} aria-hidden />
          {label}
        </button>
      ))}
    </div>
  );
}
