import { mountOverlay } from "./overlay";
import { mountScreen } from "./screen";
import { ready } from "../lang";

// The app already sends areas in this window's CSS pixels.
const screen = new URLSearchParams(location.search).get("screen");
ready.then(() => {
  if (screen) return void mountScreen(document.getElementById("ov")!, screen);
  const ov = mountOverlay(document.getElementById("ov")!, { toLocal: (r) => r });
  (window as unknown as { __ov: typeof ov }).__ov = ov;
});
