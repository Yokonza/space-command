import { logoUrl } from "./catalog";

// Catalog logo, or a quiet letter tile when there is none.
export function Logo({ logo, name, size = 36 }: { logo: string; name: string; size?: number }) {
  const url = logoUrl(logo);
  const hue = [...name].reduce((h, ch) => (h * 31 + ch.charCodeAt(0)) % 360, 7);
  return (
    <span className="logo" style={{ width: size, height: size, ["--h" as string]: hue }} aria-hidden="true">
      {url ? <img src={url} alt="" width={size * 0.6} height={size * 0.6} /> : <span style={{ fontSize: size * 0.42 }}>{name[0]}</span>}
    </span>
  );
}
