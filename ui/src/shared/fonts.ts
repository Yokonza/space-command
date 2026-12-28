// Weights each caption font really has: what we bundle, or what Windows installs.
// Fonts added from this PC are not listed; regular and bold are the two nearly every font has.
const WEIGHTS: Record<string, number[]> = {
  Geist: [300, 400, 500, 600, 700, 800],
  "Instrument Serif": [400],
  Outfit: [400, 500, 600, 700, 800],
  "Segoe UI Variable Text": [300, 400, 500, 600, 700],
  "Segoe UI": [300, 400, 600, 700],
  Arial: [400, 700],
  Georgia: [400, 700],
  "Cascadia Code": [300, 400, 500, 600, 700],
};

export const fontWeights = (font: string) => WEIGHTS[font] ?? [400, 700];

/** The weight of `font` closest to `w`; ties go to the lighter one. */
export const nearestWeight = (font: string, w: number) => fontWeights(font).reduce((a, b) => (Math.abs(b - w) < Math.abs(a - w) ? b : a));
