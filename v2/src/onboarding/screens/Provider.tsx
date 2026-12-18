import { useEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { api, openLink, PROVIDER_IDS, modelField, type Provider, type Settings, type VerifyFailure } from "@/lib/api";
import { PROVIDERS } from "@/lib/providers";
import { COPY, PRIVACY_URL, TERMS_URL } from "../copy";
import { Card, Frame, Pill } from "../Frame";
import type { OnboardingCtl } from "../useOnboarding";

type Commit = (p: Partial<Settings>, mode?: "debounce" | "now") => Promise<string | null>;

/**
 * Step 2: the user's own API key. Skippable: the status hero on Home keeps saying what is
 * missing.
 */
export function ProviderStep({
  ctl,
  settings,
  commit,
  notice,
  onChanged,
}: {
  ctl: OnboardingCtl;
  settings: Settings;
  commit: Commit;
  /** Why an existing user is back on this step after an upgrade. */
  notice: string | null;
  onChanged: () => void;
}) {
  const c = COPY.provider;
  const [provider, setProvider] = useState<Provider>(settings.provider);
  const [key, setKey] = useState("");
  const [saved, setSaved] = useState(false);
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<VerifyFailure | null>(null);
  const keyInput = useRef<HTMLInputElement>(null);
  const info = PROVIDERS[provider];

  useEffect(() => {
    api
      .hasApiKey(provider)
      .then(setSaved)
      .catch(() => setSaved(false));
    setKey("");
    setFailure(null);
  }, [provider]);

  async function store(skipVerify = false) {
    setFailure(null);
    setBusy(true);
    try {
      if (!skipVerify) await api.verifyApiKey(provider, key.trim(), settings[modelField(provider)]);
      await api.setApiKey(provider, key.trim());
      await commit({ provider }, "now");
      setKey("");
      setSaved(true);
      // The notice asked for a key; now there is one.
      if (notice) await api.dismissNotice().catch(() => {});
      onChanged();
    } catch (e) {
      setFailure(
        typeof e === "object" && e && "message" in e ? (e as VerifyFailure) : { message: String(e), rejected: true },
      );
    } finally {
      setBusy(false);
    }
  }

  return (
    <Frame
      ctl={ctl}
      title={c.title}
      lead={c.lead}
      footer={
        <>
          <Button variant="ghost" size="lg" onClick={ctl.back}>
            {COPY.common.back}
          </Button>
          <span className="flex-1" />
          <Button size="lg" variant={saved ? "default" : "outline"} onClick={ctl.next}>
            {saved ? COPY.common.continue : c.skip}
          </Button>
        </>
      }
    >
      {notice && (
        <p role="status" className="rounded-[10px] border border-separator bg-group p-3 text-[13px]">
          {notice}
        </p>
      )}

      <Card>
        <h2 className="font-semibold">{c.ownTitle}</h2>
        <div className="flex gap-2">
          <select
            aria-label="Provider"
            value={provider}
            onChange={(e) => setProvider(e.target.value as Provider)}
            className="h-9 w-32 shrink-0 rounded-md border border-input bg-card-solid/60 px-2 text-sm"
          >
            {PROVIDER_IDS.map((p) => (
              <option key={p} value={p}>
                {PROVIDERS[p].name}
              </option>
            ))}
          </select>
          <Input
            ref={keyInput}
            aria-label={`${info.name} API key`}
            type="password"
            spellCheck={false}
            autoComplete="off"
            placeholder={saved ? "Saved. Paste a new key to replace it" : info.placeholder}
            value={key}
            readOnly={busy}
            onChange={(e) => setKey(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && key.trim() && !busy && store()}
            className="min-w-0 flex-1 font-mono text-xs"
          />
        </div>
        {key.trim() && (
          <Button size="sm" className="w-fit" onClick={() => store()} disabled={busy}>
            {busy ? "Verifying…" : "Verify and save"}
          </Button>
        )}
        {failure && (
          <div role="alert" className="flex flex-wrap items-center gap-2 text-xs text-fail">
            <span>{failure.message}</span>
            {!failure.rejected && key.trim() && (
              <button
                type="button"
                onClick={() => store(true)}
                className="cursor-pointer font-medium text-primary hover:underline"
              >
                Save anyway
              </button>
            )}
          </div>
        )}
        {saved && !failure && (
          <div role="status">
            <Pill tone="ok">{c.keySaved}</Pill>
          </div>
        )}
        <p className="text-xs text-muted-foreground">{c.ownHint}</p>
      </Card>

      <p className="text-xs text-muted-foreground">
        {c.legalBefore}
        <button
          type="button"
          onClick={() => void openLink(PRIVACY_URL)}
          className="cursor-pointer font-semibold text-primary underline"
        >
          {c.privacy}
        </button>
        {c.and}
        <button
          type="button"
          onClick={() => void openLink(TERMS_URL)}
          className="cursor-pointer font-semibold text-primary underline"
        >
          {c.terms}
        </button>
        .
      </p>
    </Frame>
  );
}
