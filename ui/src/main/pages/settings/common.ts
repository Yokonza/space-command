import { useApp } from "../../../shared/store";
import { useToast } from "../../../shared/ui";

export function useS() {
  const { app, set } = useApp();
  const toast = useToast();
  const put = (path: string, value: unknown) => set(path, value).catch((e) => toast(e.message, "error"));
  return { s: app.settings, put, app };
}

export const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();
