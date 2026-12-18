import { StatusHero, type Dest } from "@/components/StatusHero";
import { Playground } from "@/components/Playground";
import { StylePresets } from "@/components/StylePresets";
import type { AppStatus, Settings } from "@/lib/api";

export function Home({
  settings,
  status,
  commit,
  go,
  runSignal,
  onWorking,
}: {
  settings: Settings;
  status: AppStatus | null;
  commit: (p: Partial<Settings>) => void;
  go: (d: Dest) => void;
  runSignal: number;
  onWorking: (w: boolean) => void;
}) {
  return (
    <div className="grid gap-5">
      <StatusHero status={status} provider={settings.provider} go={go} />
      <Playground settings={settings} go={go} runSignal={runSignal} onWorking={onWorking} />
      <StylePresets settings={settings} stylePreview={status?.style_preview ?? ""} commit={commit} />
    </div>
  );
}
