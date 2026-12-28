export { connectors, downloads } from "../catalog";

// A logo is a URL from the catalog (new URL(...).href), or empty (letter tile).
export const logoUrl = (logo: string): string | null => logo || null;
