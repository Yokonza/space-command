// The lamp beside the status word: lit when ready, dark when off, breathing while it works, cracked when something is wrong.
export type Lamp = "on" | "off" | "work" | "bad";

export function Bulb({ lamp }: { lamp: Lamp }) {
  return (
    <svg className={`bulb ${lamp}`} data-lamp={lamp} width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path className="bulb-g" d="M9.2 17.2v-1.6C7.3 14.5 6 12.6 6 10.4a6 6 0 0 1 12 0c0 2.2-1.3 4.1-3.2 5.2v1.6z" />
      <path d="M10 20.4h4" />
      {lamp === "on" && <path d="M12 .8v1.4M3.4 4.2l1.1.9M20.6 4.2l-1.1.9" />}
      {lamp === "work" && <path d="m9.6 10.6 1.6 1.7.8-2 .8 2 1.6-1.7" />}
      {lamp === "bad" && <path d="m13 4.6-2.2 3.6 2.8 1.9-2 3.4" />}
    </svg>
  );
}
