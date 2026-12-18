import { useCallback, useRef, useState } from "react";
import { api, type Preview, type Settings } from "@/lib/api";

export type PreviewState =
  | { kind: "idle" }
  | { kind: "working"; startedAt: number }
  | { kind: "done"; result: Preview; input: string; styleKey: string }
  | { kind: "error"; message: string; type: "timeout" | "provider" | "other" };

function classify(message: string): "timeout" | "provider" | "other" {
  if (/timed out/i.test(message)) return "timeout";
  if (/not found|no api key|not configured|rejected the key/i.test(message)) return "provider";
  return "other";
}

/** A request id guards against late results: cancelling just makes the answer unwanted. */
export function usePreview() {
  const [state, setState] = useState<PreviewState>({ kind: "idle" });
  const id = useRef(0);

  const run = useCallback(async (text: string, settings: Settings, styleKey: string) => {
    const mine = ++id.current;
    setState({ kind: "working", startedAt: Date.now() });
    try {
      const result = await api.previewFix(text, settings);
      if (mine === id.current) setState({ kind: "done", result, input: text, styleKey });
    } catch (e) {
      if (mine !== id.current) return;
      const message = String(e).replace(/^Error: /, "");
      setState({ kind: "error", message, type: classify(message) });
    }
  }, []);

  const cancel = useCallback(() => {
    id.current++;
    setState({ kind: "idle" });
  }, []);

  return { state, run, cancel };
}
