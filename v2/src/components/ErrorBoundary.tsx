import { Component, type ReactNode } from "react";
import { api } from "@/lib/api";

/** Last resort for a render error: report it (scrubbed in Rust) and offer a restart. */
export class ErrorBoundary extends Component<{ children: ReactNode }, { failed: boolean }> {
  state = { failed: false };

  static getDerivedStateFromError() {
    return { failed: true };
  }

  componentDidCatch(error: Error) {
    void api.reportFrontendError("boundary", error.name, error.stack ?? "");
  }

  render() {
    if (!this.state.failed) return this.props.children;
    return (
      <div role="alert" className="grid gap-3 p-6 text-sm">
        <p className="font-semibold">Something went wrong in the settings window.</p>
        <p className="text-muted-foreground">The shortcut still works. Restarting Sparkpen usually fixes this.</p>
        <button
          className="w-fit rounded-md border border-separator px-3 py-1.5"
          onClick={() => void api.restartApp().catch(() => {})}
        >
          Restart Sparkpen
        </button>
      </div>
    );
  }
}
