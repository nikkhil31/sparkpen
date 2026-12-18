import { useCallback, useEffect, useState } from "react";
import { toast } from "sonner";
import { Check, Circle } from "lucide-react";
import { Button } from "@/components/ui/button";
import { BlurInput, Input } from "@/components/ui/input";
import { Group, Row, Section } from "@/components/ui/group";
import { RadioGroup, RadioGroupItem } from "@/components/ui/radio-group";
import { api, modelField, openLink, PROVIDER_IDS, type Provider, type Settings, type VerifyFailure } from "@/lib/api";
import { PROVIDERS } from "@/lib/providers";
import { cn } from "@/lib/utils";

type Commit = (p: Partial<Settings>, mode?: "debounce" | "now") => Promise<string | null>;

/** A provider row: title and trailing key status. */
function ChoiceRow({
  id,
  value,
  title,
  trailing,
}: {
  id: string;
  value: string;
  title: React.ReactNode;
  trailing?: React.ReactNode;
}) {
  return (
    <label
      htmlFor={id}
      className="flex min-h-9 cursor-pointer items-start gap-2.5 px-3 py-2 has-[:focus-visible]:outline-2 has-[:focus-visible]:-outline-offset-2 has-[:focus-visible]:outline-ring"
    >
      <RadioGroupItem id={id} value={value} className="mt-0.5" />
      <span className="min-w-0 flex-1 font-medium">{title}</span>
      {trailing}
    </label>
  );
}

function KeyDot({ saved }: { saved: boolean }) {
  return (
    <span className={cn("mt-0.5 flex items-center gap-1.5 text-xs", saved ? "text-ok" : "text-muted-foreground")}>
      {saved ? <Check className="size-3.5" aria-hidden /> : <Circle className="size-3" aria-hidden />}
      {saved ? "Key saved" : "No key"}
    </span>
  );
}

function OwnKeyPanel({
  provider,
  settings,
  saved,
  commit,
  onChanged,
}: {
  provider: Provider;
  settings: Settings;
  saved: boolean;
  commit: Commit;
  onChanged: () => void;
}) {
  const info = PROVIDERS[provider];
  const field = modelField(provider);
  const [key, setKey] = useState("");
  const [replacing, setReplacing] = useState(false);
  const [verifying, setVerifying] = useState(false);
  const [failure, setFailure] = useState<VerifyFailure | null>(null);
  const [testing, setTesting] = useState(false);
  const [test, setTest] = useState<{ ok: boolean; msg: string } | null>(null);
  const [confirmRemove, setConfirmRemove] = useState(false);

  // A different provider is a different key: reset all local state.
  useEffect(() => {
    setKey("");
    setReplacing(false);
    setFailure(null);
    setTest(null);
    setConfirmRemove(false);
  }, [provider]);

  const showInput = !saved || replacing;
  const model = settings[field];
  const oddPrefix = key.trim().length > 4 && !key.trim().startsWith(info.prefix);

  async function save(skipVerify = false) {
    setFailure(null);
    if (!skipVerify) {
      setVerifying(true);
      try {
        await api.verifyApiKey(provider, key.trim(), model);
      } catch (e) {
        setFailure(e as VerifyFailure);
        setVerifying(false);
        return;
      }
      setVerifying(false);
    }
    try {
      await api.setApiKey(provider, key);
      setKey("");
      setReplacing(false);
      onChanged();
      toast.success(`${info.name} key saved to your keychain.`);
    } catch (e) {
      setFailure({ message: String(e), rejected: true });
    }
  }

  async function runTest() {
    setTesting(true);
    setTest(null);
    try {
      const out = await api.previewFix("this sentence have a mistake", { ...settings, provider });
      setTest({ ok: true, msg: `${(out.elapsed_ms / 1000).toFixed(1)} s · “${out.fixed}”` });
    } catch (e) {
      setTest({ ok: false, msg: String(e).replace(/^Error: /, "") });
    } finally {
      setTesting(false);
    }
  }

  async function remove() {
    await api.setApiKey(provider, "").catch((e) => toast.error(String(e)));
    setConfirmRemove(false);
    setTest(null);
    onChanged();
  }

  return (
    <Section
      title={info.name}
      footer={
        <>
          <button
            type="button"
            onClick={() => openLink(info.keyUrl)}
            className="cursor-pointer text-primary hover:underline"
          >
            Get a key ↗
          </button>{" "}
          · Stored in your OS keychain. {info.privacy}
        </>
      }
    >
      <Group>
        <Row label="API key">
          {showInput ? (
            <div className="flex min-w-0 flex-1 justify-end gap-2">
              <Input
                aria-label={`${info.name} API key`}
                type="password"
                spellCheck={false}
                autoComplete="off"
                placeholder={info.placeholder}
                value={key}
                readOnly={verifying}
                onChange={(e) => setKey(e.target.value)}
                onKeyDown={(e) => e.key === "Enter" && key.trim() && !verifying && save()}
                className="h-7 max-w-52 font-mono text-xs"
              />
              <Button size="sm" onClick={() => save()} disabled={!key.trim() || verifying}>
                {verifying ? "Verifying…" : "Verify and save"}
              </Button>
            </div>
          ) : (
            <span className="flex items-center gap-2">
              <span className="tracking-widest text-muted-foreground" aria-hidden>
                ••••••••••••
              </span>
              <span className="text-xs text-ok">Saved</span>
              <Button size="sm" variant="outline" onClick={() => setReplacing(true)}>
                Replace
              </Button>
            </span>
          )}
        </Row>
        {oddPrefix && showInput && (
          <p className="px-3 py-1.5 text-xs text-amber">
            This doesn't look like an {info.name} key. It will still be tried.
          </p>
        )}
        {failure && (
          <div role="alert" className="flex flex-wrap items-center gap-2 px-3 py-1.5 text-xs text-fail">
            <span>{failure.message}</span>
            {!failure.rejected && key.trim() && (
              <button
                type="button"
                onClick={() => save(true)}
                className="cursor-pointer font-medium text-primary hover:underline"
              >
                Save anyway
              </button>
            )}
          </div>
        )}
        <Row label="Model">
          <BlurInput
            aria-label={`${info.name} model`}
            list={`models-${provider}`}
            spellCheck={false}
            value={model}
            onCommit={(v) => commit({ [field]: v.trim() } as Partial<Settings>, "now")}
            className="h-7 max-w-56 font-mono text-xs"
          />
          <datalist id={`models-${provider}`}>
            {info.suggestions.map((m) => (
              <option key={m} value={m} />
            ))}
          </datalist>
        </Row>
        {saved && (
          <>
            <Row label="Test">
              <span className="flex items-center gap-2">
                {test && (
                  <span
                    role={test.ok ? "status" : "alert"}
                    className={cn("max-w-44 truncate text-xs", test.ok ? "text-ok" : "text-fail")}
                    title={test.msg}
                  >
                    {test.ok ? "✓" : "✕"} {test.msg}
                  </span>
                )}
                <Button size="sm" variant="outline" onClick={runTest} disabled={testing}>
                  {testing ? "Testing…" : "Run test"}
                </Button>
              </span>
            </Row>
            {confirmRemove ? (
              <Row label="Remove this key?" className="bg-muted/30">
                <span className="flex gap-2">
                  <Button size="sm" variant="ghost" onClick={() => setConfirmRemove(false)}>
                    Cancel
                  </Button>
                  <Button size="sm" variant="outline" className="border-fail text-fail" onClick={remove}>
                    Remove
                  </Button>
                </span>
              </Row>
            ) : (
              <button
                type="button"
                onClick={() => setConfirmRemove(true)}
                className="flex min-h-9 w-full cursor-pointer items-center px-3 py-1.5 text-left text-fail hover:bg-muted/50"
              >
                Remove key…
              </button>
            )}
          </>
        )}
      </Group>
    </Section>
  );
}

export function AISection({
  settings,
  commit,
  refreshStatus,
}: {
  settings: Settings;
  commit: Commit;
  refreshStatus: () => void;
}) {
  const selected = settings.provider;
  const [saved, setSaved] = useState<Record<string, boolean>>({});

  const loadKeys = useCallback(async () => {
    const entries = await Promise.all(
      PROVIDER_IDS.map(async (p) => [p, await api.hasApiKey(p).catch(() => false)] as const),
    );
    setSaved(Object.fromEntries(entries));
    refreshStatus();
  }, [refreshStatus]);

  useEffect(() => {
    loadKeys();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  return (
    <div className="grid gap-5">
      <Section title="Provider" footer="Fixes are made with your own API key. You pay your provider.">
        <Group>
          <RadioGroup
            value={selected}
            onValueChange={(v) => commit({ provider: v as Provider }, "now")}
            aria-label="Provider"
            className="gap-0 divide-y divide-separator"
          >
            {PROVIDER_IDS.map((p) => (
              <ChoiceRow
                key={p}
                id={`prov-${p}`}
                value={p}
                title={PROVIDERS[p].name}
                trailing={<KeyDot saved={!!saved[p]} />}
              />
            ))}
          </RadioGroup>
        </Group>
      </Section>
      <OwnKeyPanel
        provider={selected}
        settings={settings}
        saved={!!saved[selected]}
        commit={commit}
        onChanged={loadKeys}
      />
    </div>
  );
}
