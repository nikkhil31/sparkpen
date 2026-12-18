import type { AppStatus, Settings } from "@/lib/api";
import type { OnboardingCtl } from "./useOnboarding";
import { Welcome } from "./screens/Welcome";
import { ProviderStep } from "./screens/Provider";
import { Permission } from "./screens/Permission";
import { Hotkey } from "./screens/Hotkey";
import { TryIt } from "./screens/TryIt";
import { Finish } from "./screens/Finish";

type Commit = (p: Partial<Settings>, mode?: "debounce" | "now") => Promise<string | null>;

/** The welcome flow: one screen per step, chosen by the controller. */
export function Onboarding({
  ctl,
  settings,
  commit,
  status,
  hotkeySignal,
  onChanged,
}: {
  ctl: OnboardingCtl;
  settings: Settings;
  commit: Commit;
  status: AppStatus | null;
  hotkeySignal: number;
  onChanged: () => void;
}) {
  switch (ctl.step) {
    case "provider":
      return (
        <ProviderStep
          ctl={ctl}
          settings={settings}
          commit={commit}
          notice={status?.notice ?? null}
          onChanged={onChanged}
        />
      );
    case "permission":
      return <Permission ctl={ctl} />;
    case "hotkey":
      return <Hotkey ctl={ctl} settings={settings} commit={commit} />;
    case "try":
      return <TryIt ctl={ctl} settings={settings} hotkeySignal={hotkeySignal} />;
    case "finish":
      return <Finish ctl={ctl} />;
    default:
      return <Welcome ctl={ctl} wayland={status?.wayland === true} />;
  }
}
