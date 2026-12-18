import type { Provider } from "@/lib/api";

export interface ProviderInfo {
  name: string;
  placeholder: string;
  /** Only warns, never blocks: key formats change. */
  prefix: string;
  keyUrl: string;
  keyUrlLabel: string;
  suggestions: string[];
  privacy: string;
}

// Model ids and console URLs must be checked against each vendor's live list before release.
export const PROVIDERS: Record<Provider, ProviderInfo> = {
  anthropic: {
    name: "Anthropic",
    placeholder: "sk-ant-…",
    prefix: "sk-ant-",
    keyUrl: "https://console.anthropic.com/settings/keys",
    keyUrlLabel: "console.anthropic.com",
    suggestions: ["claude-haiku-4-5-20251001", "claude-sonnet-4-5"],
    privacy: "Fixes go straight to Anthropic, not through our servers.",
  },
  openai: {
    name: "OpenAI",
    placeholder: "sk-…",
    prefix: "sk-",
    keyUrl: "https://platform.openai.com/api-keys",
    keyUrlLabel: "platform.openai.com",
    suggestions: ["gpt-4.1-mini", "gpt-4o-mini", "gpt-5-mini"],
    privacy: "Fixes go straight to OpenAI, not through our servers.",
  },
  gemini: {
    name: "Google Gemini",
    placeholder: "AIza…",
    prefix: "AIza",
    keyUrl: "https://aistudio.google.com/apikey",
    keyUrlLabel: "aistudio.google.com",
    suggestions: ["gemini-3.5-flash-lite", "gemini-3.1-flash-lite"],
    privacy: "Fixes go straight to Google, not through our servers.",
  },
  "open-router": {
    name: "OpenRouter",
    placeholder: "sk-or-…",
    prefix: "sk-or-",
    keyUrl: "https://openrouter.ai/keys",
    keyUrlLabel: "openrouter.ai",
    suggestions: ["anthropic/claude-haiku-4.5", "openai/gpt-4.1-mini"],
    privacy: "Fixes go through OpenRouter to the model's provider, not through our servers.",
  },
};

export function providerName(p: Provider): string {
  return PROVIDERS[p].name;
}
