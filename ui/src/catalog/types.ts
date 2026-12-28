// Shared catalog types. Kept stable: the UI and the catalog data both depend on them.

export interface Field {
  key: string;
  label: string;
  secret: boolean;
  help: string;
  optional?: boolean;
  /** Where the person makes this key or token. */
  link?: string;
}

export interface Connector {
  id: string;
  name: string;
  kind: "app" | "model" | "voice" | "agent";
  logo: string;
  summary: string;
  abilities: string[];
  fields: Field[];
  docs: string;
  local: boolean;
  /** Roles it can fill (the one list the app checks `choose` against). Apps have none. */
  roles?: ("brain" | "vision" | "hear" | "speak" | "code")[];
  /** Why it cannot work yet. Its card says so and offers no Connect button. */
  unsupported?: string;
}

export interface Downloadable {
  id: string;
  name: string;
  /** "wake": the wake word model, fetched when the person turns the wake word on; not listed with the others. */
  role: "hear" | "speak" | "brain" | "vision" | "wake";
  logo: string;
  size_mb: number;
  ram_mb: number;
  gpu: string;
  languages: string[];
  licence: string;
  summary: string;
  details: string[];
  /** Speaking voices: honest speed label with the measured time to first sound. */
  badge?: string;
  url: string;
  sha256: string;
  files: { url: string; sha256: string; size: number }[];
  /** Ollama model name ("qwen3.5:4b"): pulled by the local Ollama instead of files. */
  ollama?: string;
}
