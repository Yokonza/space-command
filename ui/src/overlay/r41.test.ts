// r41: "Thinking" gives way to the answer, and nothing of what streamed stays when the answer ends in other words.
import { Captions } from "./captions";

const o = { replies: true, background: "none", text_size: 25, font: "Geist", weight: 600, color: "auto", lines: 2, character_size: 64, expressive: "full", x: 0.5, y: 0.04, glow: true, glow_color: "#7C74FF", voice_lines: true, hide_when_idle: false };

it.each(["soft", "type", "fade", "blur", "none"])("the caption shows the answer and only the answer (%s)", (animation) => {
  const c = new Captions();
  document.body.append(c.el);
  c.style({ ...o, animation } as never);
  const seen = () => [...c.el.querySelectorAll(".w")].map((w) => w.textContent).join(" ");
  c.reply("a", "Thinking", false); // the app sends this after 700 ms, with the id of the answer
  c.reply("a", "The capital", false);
  c.reply("a", "The capital of France is Paris.", true);
  expect(seen()).toBe("The capital of France is Paris.");
  c.reply("b", "Thinking", false);
  c.reply("b", "I wrote a polite reply in Body for you", false);
  c.reply("b", "I could not check that. Stopped.", true);
  expect(seen()).toBe("I could not check that. Stopped.");
});
