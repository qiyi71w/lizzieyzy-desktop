export function currentToolInput(input: ToolInput, token: string, version: number, enabled: boolean) {
  return enabled && !!token && input.kind === "action" && input.token === token && input.version === version;
}

/** Full snapshots: sequence orders deliveries; version changes only with actionable state. */
export interface ToolSnapshot {
  token: string;
  version: number;
  sequence: number;
  html: string;
  values: Record<string, string>;
  theme: Record<string, string>;
  styles: Record<string, string>;
  focus: string | null;
  disabled: boolean;
}

export type ToolInput = { kind: "ready"; token?: string } | {
  kind: "action";
  token: string;
  version: number;
  key: string;
  value?: string;
  field?: string;
  event: "click" | "change" | "draft" | "key";
  shift?: boolean;
  ctrl?: boolean;
  alt?: boolean;
  meta?: boolean;
};
