import { useState } from "react";
import { ChevronRight } from "lucide-react";
import { Textarea } from "@/components/ui/input";
import { Group, Row, Section, Segmented } from "@/components/ui/group";
import type { Length, Settings, Spelling, Tone } from "@/lib/api";

const MAX_NOTE = 300;

export function StylePresets({
  settings,
  stylePreview,
  commit,
}: {
  settings: Settings;
  /** The instruction text built in Rust from the saved settings. */
  stylePreview: string;
  commit: (p: Partial<Settings>) => void;
}) {
  const [noteOpen, setNoteOpen] = useState(settings.prompt_extra.length > 0);
  const set = (patch: Partial<Settings["style"]>) => commit({ style: { ...settings.style, ...patch } });

  return (
    <Section
      title="Writing style"
      footer={
        stylePreview ? (
          <span data-selectable>Sends: “{stylePreview}”</span>
        ) : (
          "Nothing extra is sent. Your tone and spelling are kept."
        )
      }
    >
      <Group>
        <Row label="Tone">
          <Segmented<Tone>
            label="Tone"
            value={settings.style.tone}
            onChange={(tone) => set({ tone })}
            options={[
              { value: "keep", label: "Keep" },
              { value: "casual", label: "Casual" },
              { value: "formal", label: "Formal" },
              { value: "friendly", label: "Friendly" },
            ]}
          />
        </Row>
        <Row label="Length">
          <Segmented<Length>
            label="Length"
            value={settings.style.length}
            onChange={(length) => set({ length })}
            options={[
              { value: "keep", label: "Keep" },
              { value: "concise", label: "Concise" },
            ]}
          />
        </Row>
        <Row label="Spelling">
          <Segmented<Spelling>
            label="Spelling"
            value={settings.style.spelling}
            onChange={(spelling) => set({ spelling })}
            options={[
              { value: "auto", label: "Auto" },
              { value: "us", label: "US" },
              { value: "uk", label: "UK" },
            ]}
          />
        </Row>
        <div>
          <button
            type="button"
            aria-expanded={noteOpen}
            onClick={() => setNoteOpen((o) => !o)}
            className="flex min-h-9 w-full cursor-pointer items-center justify-between px-3 py-1.5 text-left"
          >
            <span>Note</span>
            <span className="flex items-center gap-1 text-muted-foreground">
              {settings.prompt_extra.trim() ? "Edit" : "Add a note"}
              <ChevronRight
                className={`size-4 transition-transform duration-[180ms] ${noteOpen ? "rotate-90" : ""}`}
                aria-hidden
              />
            </span>
          </button>
          {noteOpen && (
            <div className="fade-in grid gap-1 px-3 pb-3">
              <label htmlFor="note" className="sr-only">
                Custom note
              </label>
              <Textarea
                id="note"
                rows={2}
                maxLength={MAX_NOTE}
                value={settings.prompt_extra}
                placeholder="e.g. Never change code identifiers."
                onChange={(e) => commit({ prompt_extra: e.target.value })}
                className="min-h-14"
                aria-describedby="note-count"
              />
              <span id="note-count" className="text-right text-xs tabular-nums text-muted-foreground">
                {settings.prompt_extra.length}/{MAX_NOTE}
              </span>
            </div>
          )}
        </div>
      </Group>
    </Section>
  );
}
