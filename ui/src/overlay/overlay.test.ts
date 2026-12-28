import { Captions, busyFor, inkFor, readingMs } from "./captions";
import { Director, MOODS } from "./acting";

const o = { replies: true, background: "glass", text_size: 25, font: "Geist", weight: 560, color: "auto", animation: "blur", lines: 2, character_size: 64, expressive: "full", x: 0.5, y: 0.04, glow: true, glow_color: "#7C74FF", voice_lines: true, hide_when_idle: true } as const;

describe("captions", () => {
  it("keeps shown words in place, only changes the last one, and centres the block", () => {
    const c = new Captions();
    document.body.append(c.el);
    c.style({ ...o });
    c.reply("a", "Hello the", true);
    const first = c.el.querySelectorAll(".w")[0];
    c.reply("a", "Hello there friend", false);
    const words = c.el.querySelectorAll(".w");
    expect(words[0]).toBe(first);
    expect([...words].map((w) => w.textContent)).toEqual(["Hello", "there", "friend"]);
    expect(c.el.style.transform).toMatch(/translateX/); // centred on the character by its own spring
  });

  it("Soft types each word letter by letter, and each letter fades in from a blur", () => {
    const c = new Captions();
    document.body.append(c.el);
    c.style({ ...o, animation: "soft" });
    c.reply("a", "Hi you", false);
    c.reply("a", "Hi yours", false);
    expect([...c.el.querySelectorAll(".w")].map((w) => w.querySelectorAll(".c").length)).toEqual([2, 5]);
    expect(c.el.dataset.anim).toBe("soft");
  });

  it("does nothing when only the logo is wanted", () => {
    const c = new Captions();
    c.style({ ...o, replies: false });
    c.reply("a", "Hi", true);
    expect(c.el.querySelectorAll(".w").length).toBe(0);
  });

  it("a pinned reply stays until closed; replay is hidden without a voice", () => {
    vi.useFakeTimers();
    try {
      const c = new Captions();
      document.body.append(c.el);
      c.style({ ...o });
      c.reply("p", "Stay here", true);
      c.pin(true);
      vi.advanceTimersByTime(60_000);
      expect(c.active).toBe(true);
      expect(c.current).toBe("Stay here");
      c.reply("q", "Next one", true); // a new reply keeps the pin
      vi.advanceTimersByTime(60_000);
      expect(c.active).toBe(true);
      c.stop(); // close
      vi.advanceTimersByTime(1000);
      expect(c.active).toBe(false);
      expect(c.pinned).toBe(false);
      c.canReplay(false);
      expect(c.tools.querySelector<HTMLElement>('[data-a="replay"]')!.hidden).toBe(true);
    } finally {
      vi.useRealTimers();
    }
  });

  it("Auto colour picks dark text over a bright desktop, light otherwise; Light and Dark are fixed", () => {
    expect(inkFor("auto", 0.8)).toBe("dark");
    expect(inkFor("auto", 0.15)).toBe("light");
    expect(inkFor("auto", 0.4)).toBe("dark"); // light grey (170, 170, 170): white words would be 2.3:1
    expect(inkFor("auto", null)).toBe("light"); // could not read the desktop
    expect(inkFor("light", 0.9)).toBe("light");
    expect(inkFor("dark", 0.1)).toBe("dark");
    // with a text background, Auto weighs the desktop by how much of it shows through
    expect(inkFor("auto", 0.95, "glass")).toBe("dark");
    expect(inkFor("auto", 0.15, "glass")).toBe("light");
    expect(inkFor("auto", 0.4, "glass")).toBe("light"); // glass darkens light grey: white words, 4.8:1 in the app
    expect(inkFor("auto", 0.8, "glass")).toBe("dark");
    expect(inkFor("auto", 1, "dark")).toBe("light");
    expect(inkFor("dark", 0.9, "glass")).toBe("light"); // fixed colours keep white text on a background
    // a busy desktop (half white, half black) no ink reads well against: a panel goes behind the words
    expect(busyFor("auto", [1, 1, 0, 0])).toBe(true);
    expect(busyFor("auto", [1, 1, 0, 0], "glass")).toBe(true);
    expect(busyFor("auto", [0.4, 0.42, 0.38])).toBe(false); // plain light grey: dark words are enough
    expect(busyFor("auto", [0, 0.05])).toBe(false);
    expect(busyFor("auto", [1, 0], "dark")).toBe(false); // the dark panel is already there
    expect(busyFor("light", [1, 0])).toBe(false); // a colour the person chose is kept
    expect(busyFor("auto", null)).toBe(false);
    const busy = new Captions();
    busy.style({ ...o, background: "none" });
    busy.backdrop([1, 0, 1, 0]);
    expect(busy.el.dataset.busy).toBe("");
    busy.backdrop([0.9, 0.95]);
    expect(busy.el.dataset.busy).toBeUndefined();
    expect(busy.el.dataset.ink).toBe("dark");
    const c = new Captions();
    c.style({ ...o, background: "none" });
    expect(c.el.dataset.ink).toBe("light");
    c.backdrop([0.9]);
    expect(c.el.dataset.ink).toBe("dark");
    c.style({ ...o, background: "none", text_size: 30 }); // a later settings change keeps the sample
    expect(c.el.dataset.ink).toBe("dark");
    c.style({ ...o, color: "light" });
    expect(c.el.dataset.ink).toBe("light");
  });

  it("reading time follows the spec", () => {
    expect(readingMs(1)).toBe(3000);
    expect(readingMs(10)).toBe(5000);
    expect(readingMs(100)).toBe(10000);
  });
});

describe("acting", () => {
  it("every contract mood has its own pose and settles back to rest", () => {
    expect(MOODS.length).toBe(21);
    const d = new Director();
    d.set("happy");
    for (let i = 0; i < 30; i++) d.update(1 / 60);
    expect(d.rig.v.curve).toBeGreaterThan(0.5);
    d.set("worried"); // interrupt: blends from where it is
    d.update(1 / 60);
    expect(d.rig.v.curve).toBeGreaterThan(0.3);
    for (let i = 0; i < 120; i++) d.update(1 / 60);
    expect(d.rig.v.slant).toBeLessThan(-0.5);
  });

  it("still mode keeps the body at rest but lets the eyes act", () => {
    const d = new Director();
    d.expressive = "still";
    d.set("surprised");
    for (let i = 0; i < 120; i++) d.update(1 / 60);
    expect(Math.abs(d.rig.v.y)).toBeLessThan(0.01);
    expect(d.rig.v.eye).toBeGreaterThan(1.2);
  });

  it("holds still after a while of idle, so it needs no frames between blinks", () => {
    const d = new Director();
    d.set("idle");
    for (let i = 0; i < 60; i++) d.update(1 / 60);
    expect(d.busy).toBe(true); // still breathing
    for (let i = 0; i < 60 * 8; i++) d.update(1 / 60);
    expect(d.resting).toBe(true);
    let quiet = false;
    for (let i = 0; i < 600 && !quiet; i++) (d.update(1 / 60), (quiet = !d.busy));
    expect(quiet).toBe(true);
  });
  it("listening loudness opens the eyes a little", () => {
    const d = new Director();
    d.set("listening");
    for (let i = 0; i < 60; i++) (d.setLevel(1), d.update(1 / 60)); // the app sends 30 a second
    expect(d.rig.target.open).toBeGreaterThan(1.1);
    for (let i = 0; i < 60; i++) d.update(1 / 60); // the stream stopped: the eyes settle back
    expect(d.rig.target.open).toBeLessThan(1.07);
  });
});

describe("bar", () => {
  it("arrow up brings back earlier requests and Escape keeps the draft", async () => {
    localStorage.setItem("sc.bar.past", JSON.stringify(["kept by an older version"]));
    const { fake: app } = await import("../shared/api");
    const run = app.run.bind(app); // History's, newest first
    const past = vi.spyOn(app, "run").mockImplementation(((cmd: "history", a: never) => (cmd === "history" ? Promise.resolve([{ text: "second" }, { text: "first" }]) : run(cmd, a))) as never);
    document.body.innerHTML = `<div class="bar"><input id="q"/><div class="modes"><button data-v="ask"></button></div><button id="say"></button><button id="mic"></button><button id="send"></button><button id="stop" hidden></button><div class="queue"></div><ol class="steps"></ol><div class="note"></div><div class="answer"></div><div class="cards"></div></div>`;
    globalThis.ResizeObserver ??= class { observe() {} unobserve() {} disconnect() {} } as never;
    const { mountBar } = await import("../bar/bar");
    mountBar();
    window.dispatchEvent(new Event("focus")); // the bar opens
    await vi.waitFor(() => expect(past).toHaveBeenCalledWith("history", { query: "" }));
    await new Promise((r) => setTimeout(r));
    past.mockRestore();
    expect(localStorage.getItem("sc.bar.past")).toBeNull();
    const q = document.getElementById("q") as HTMLInputElement;
    q.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowUp", bubbles: true }));
    expect(q.value).toBe("second");
    q.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowUp", bubbles: true }));
    expect(q.value).toBe("first");
    q.value = "draft words";
    q.dispatchEvent(new Event("input"));
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    expect(localStorage.getItem("sc.bar.draft")).toBe("draft words");
  });
  it("What can I say? opens the main window's list of orders", async () => {
    const { fake } = await import("../shared/api");
    const run = vi.spyOn(fake, "run");
    (document.getElementById("say") as HTMLButtonElement).click();
    expect(run).toHaveBeenCalledWith("open_main", { page: "say" });
    run.mockRestore();
  });
  it("counts requests waiting behind a running one, and marks agent cards as not proof", async () => {
    const { fake } = await import("../shared/api");
    const q = document.getElementById("q") as HTMLInputElement;
    fake.emit("task", { id: "busy", title: "T", status: "running", step: 1, steps: 2, detail: "Working" });
    expect((document.getElementById("stop") as HTMLButtonElement).hidden).toBe(false);
    expect((document.getElementById("say") as HTMLButtonElement).hidden).toBe(true); // Stop takes its place
    q.value = "next one";
    q.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    expect(document.querySelector(".queue")!.textContent).toBe("1 waiting");
    await vi.waitFor(() => expect(document.querySelector(".queue")!.textContent).toBe("")); // it started
    fake.emit("task", { id: "busy2", title: "T", status: "running", step: 1, steps: 2, detail: "Working", waiting: 3 });
    expect(document.querySelector(".queue")!.textContent).toBe("3 waiting"); // the app's count, from any window or voice
    fake.emit("task", { id: "busy2", title: "T", status: "done", step: 2, steps: 2, detail: "Done", waiting: 0 });
    expect(document.querySelector(".queue")!.textContent).toBe("");
    fake.emit("card", { title: "Codex finished", text: "<b>All tests pass</b>" });
    const card = document.querySelector(".cardx")!;
    expect(card.querySelector("p")!.textContent).toBe("<b>All tests pass</b>"); // shown as text, never as markup
    expect(card.textContent).toContain("not proof");
  });
  it("shows the window a running task is bound to, and drops it when the task ends", async () => {
    const { fake } = await import("../shared/api");
    const lock = () => document.querySelector(".lock")!.textContent;
    fake.emit("task", { id: "t9", title: "T", status: "running", step: 1, steps: 2, detail: "Working" });
    fake.emit("target", { id: "t9", title: "Orders - Microsoft Edge" });
    expect(lock()).toBe("Working in: Orders - Microsoft Edge");
    fake.emit("target", { id: "old", title: "Other" }); // another task's window is not shown
    expect(lock()).toBe("Working in: Orders - Microsoft Edge");
    fake.emit("task", { id: "t9", title: "T", status: "stopped", step: 2, steps: 2, detail: "Stopped" });
    expect(lock()).toBe("");
  });
  it("only the logo: shows no reply text and clears one on screen, the status line stays", async () => {
    const { fake, invoke } = await import("../shared/api");
    const answer = document.querySelector(".answer")!;
    fake.emit("reply", { id: "r1", text: "Here is the answer", done: true });
    expect(answer.textContent).toBe("Here is the answer");
    await invoke("set", { path: "overlay.replies", value: false });
    await vi.waitFor(() => expect(answer.textContent).toBe("")); // turned off while on screen
    expect(answer.classList.contains("show")).toBe(false);
    fake.emit("reply", { id: "r2", text: "Hidden words", done: true });
    expect(answer.textContent).toBe("");
    fake.emit("task", { id: "t9", title: "T", status: "stopped", step: 1, steps: 1, detail: "x" });
    expect(document.querySelector(".note")!.textContent).toBe("Stopped.");
    await invoke("set", { path: "overlay.replies", value: true });
  });
});

describe("3D body", () => {
  it("reports no WebGL2 so draw() falls back to the 2D body", async () => {
    const { drawBody3d } = await import("./body3d");
    const { REST } = await import("./character");
    const ctx = { getTransform: () => new DOMMatrix() } as unknown as CanvasRenderingContext2D;
    const gl2 = HTMLCanvasElement.prototype.getContext;
    HTMLCanvasElement.prototype.getContext = (() => null) as typeof gl2;
    try {
      expect(drawBody3d(ctx, REST, { blink: 0, bars: [], t: 0 }, 1)).toBe(false);
    } finally {
      HTMLCanvasElement.prototype.getContext = gl2;
    }
  });
});

describe("caption colour on the desktop", () => {
  it("asks the app once per reply for the brightness behind the caption and sets the ink", async () => {
    const { fake } = await import("../shared/api");
    const { mountOverlay } = await import("./overlay");
    const run = fake.run;
    const asked: unknown[] = [];
    fake.run = async (cmd: string, args: unknown) => (cmd === "backdrop" ? (asked.push(args), [0.9]) : run(cmd, args));
    vi.stubGlobal("requestAnimationFrame", () => 0); // jsdom has no 2D canvas: keep the draw loop asleep
    const root = document.createElement("div");
    Object.defineProperty(root, "clientWidth", { value: 1200 }); // jsdom does no layout
    document.body.append(root);
    const ov = mountOverlay(root, { toLocal: (r) => r, hot: () => {} });
    try {
      await vi.waitFor(() => expect(ov.caps.o).toBeTruthy()); // the fake's defaults: Auto colour, no background
      fake.emit("reply", { id: "b1", text: "Hello", done: false });
      fake.emit("reply", { id: "b1", text: "Hello there", done: true });
      
      await vi.waitFor(() => expect(ov.caps.el.dataset.ink).toBe("dark"));
      // Only this overlay's own: one of a test before may still be asking.
      const own = (asked as { rect: number[] }[]).filter((a) => a.rect[0] === 260);
      expect(own.length).toBe(1);
      const { rect } = own[0];
      expect(rect.length).toBe(4);
      expect(rect[2]).toBe(680); // the caption's widest
      expect(rect[0]).toBe(600 - 340); // centred under the character
      expect(rect[3]).toBeGreaterThan(0);
    } finally {
      fake.run = run;
      ov.caps.stop();
      ov.destroy();
      vi.unstubAllGlobals();
    }
  });
});

describe("guide that teaches", () => {
  it("rings the control, points an arrow from the pointer and labels the step; null clears it", async () => {
    const { fake } = await import("../shared/api");
    const { mountOverlay } = await import("./overlay");
    const root = document.createElement("div");
    document.body.append(root);
    const ov = mountOverlay(root, { toLocal: (r) => r, hot: () => {} });
    try {
      fake.emit("guide", { area: [100, 100, 60, 20], pointer: [500, 400, 1, 1], label: "Click Bold", i: 2, of: 3 });
      const box = root.querySelector<HTMLElement>(".teach")!;
      expect(box.classList.contains("on")).toBe(true);
      expect(box.style.transform).toBe("translate(90px, 90px)");
      expect(box.style.width).toBe("80px");
      expect(root.querySelector(".teach-l")!.textContent).toBe("Step 2 of 3: Click Bold");
      const arrow = root.querySelector<SVGPathElement>(".teach-arrow path")!;
      const [sx, sy] = arrow.getAttribute("d")!.slice(1).split(" ").map(Number);
      expect(Math.hypot(sx - 500, sy - 400)).toBeLessThan(20); // starts at the pointer
      // The pointer is already on the control: no arrow.
      fake.emit("guide", { area: [100, 100, 60, 20], pointer: [120, 105, 1, 1], label: "Click Bold", i: 2, of: 3 });
      expect(root.querySelector(".teach-arrow")!.classList.contains("on")).toBe(false);
      fake.emit("guide", null);
      expect(box.classList.contains("on")).toBe(false);
      expect(root.querySelector(".teach-l")!.classList.contains("on")).toBe(false);
    } finally {
      ov.destroy();
    }
  });
});

describe("caption fonts", () => {
  it("a font saved after start reaches the captions when it is chosen", async () => {
    const { invoke } = await import("../shared/api");
    const { mountOverlay } = await import("./overlay");
    const added: string[] = [];
    vi.stubGlobal("requestAnimationFrame", () => 0); // jsdom has no 2D canvas for the character's frames
    vi.stubGlobal(
      "FontFace",
      class {
        constructor(public family: string) {}
        load = () => Promise.resolve(this);
      },
    );
    Object.defineProperty(document, "fonts", { configurable: true, value: { add: (f: { family: string }) => added.push(f.family), ready: Promise.resolve() } });
    const root = document.createElement("div");
    document.body.append(root);
    const ov = mountOverlay(root, { toLocal: (r) => r, hot: () => {} });
    try {
      await invoke("font_import", { name: "Brand Caps.woff2", data: [1, 2, 3] });
      await invoke("set", { path: "overlay.font", value: "Brand Caps" });
      await vi.waitFor(() => expect(added).toEqual(["Brand Caps"]));
    } finally {
      ov.destroy();
      vi.unstubAllGlobals();
      delete (document as { fonts?: unknown }).fonts;
    }
  });
});

describe("r33m: showing what it does", () => {
  const mount = async () => {
    const { fake } = await import("../shared/api");
    const { mountOverlay } = await import("./overlay");
    vi.stubGlobal("requestAnimationFrame", () => 0); // jsdom has no 2D canvas for the character's frames
    const root = document.createElement("div");
    document.body.append(root);
    return { fake, root, ov: mountOverlay(root, { toLocal: (r) => r, hot: () => {} }) };
  };

  it("Animation: Off in Settings stills the overlay as Windows' reduced motion does", async () => {
    const { invoke } = await import("../shared/api");
    const matches = vi.spyOn(window, "matchMedia").mockReturnValue({ matches: false, addEventListener() {}, removeEventListener() {} } as unknown as MediaQueryList);
    const { root, ov } = await mount();
    matches.mockRestore();
    try {
      await vi.waitFor(() => expect(root.hasAttribute("data-still")).toBe(false));
      await invoke("set", { path: "motion", value: "off" });
      await vi.waitFor(() => expect(root.hasAttribute("data-still")).toBe(true));
      await invoke("set", { path: "motion", value: "full" });
      await vi.waitFor(() => expect(root.hasAttribute("data-still")).toBe(false));
    } finally {
      ov.destroy();
    }
  });

  it("a task in one window gets a line round it, and the aura shows as for one over the whole screen", async () => {
    const { fake, root, ov } = await mount();
    try {
      fake.emit("control", { on: true, label: "Save", area: [10, 10, 20, 20], window: [0, 0, 400, 300] });
      const line = root.querySelector<HTMLElement>(".win-line")!;
      expect(line.classList.contains("on")).toBe(true);
      expect([line.style.width, line.style.height]).toEqual(["400px", "300px"]);
      expect(ov.glow.target).toBe(1); // the owner, 27 Dec: the aura shows whenever it uses the PC
      fake.emit("control", { on: true, label: "here", area: [10, 10, 20, 20], window: null });
      expect(line.classList.contains("on")).toBe(false);
      expect(ov.glow.target).toBe(1);
    } finally {
      ov.destroy();
    }
  });

  it("r36p: marks, numbers and the pill's state reach a screen reader through the replies' polite line", async () => {
    const { fake, root, ov } = await mount();
    try {
      const sr = () => root.querySelector<HTMLElement>(".cap [aria-live]")!.textContent;
      fake.emit("numbers", [{ n: 1, area: [0, 0, 10, 10] }, { n: 2, area: [20, 0, 10, 10] }]);
      expect(sr()).toBe("Numbers 1 to 2 are on screen. Say one to pick it.");
      fake.emit("marks", [{ kind: "circle", area: [0, 0, 40, 20], text: "Save" }]);
      expect(sr()).toBe("Marked: Save.");
      fake.emit("control", { on: true, label: "Save", area: [10, 10, 20, 20] });
      expect(sr()).toMatch(/^Space Command is in control\. Esc.* to stop$/);
    } finally {
      ov.destroy();
    }
  });

  it("numbers leave after 20 s and marks after 10 s; null clears both at once", async () => {
    vi.useFakeTimers();
    const { fake, root, ov } = await mount();
    try {
      fake.emit("numbers", [{ n: 1, area: [0, 0, 10, 10] }, { n: 2, area: [20, 0, 10, 10] }]);
      fake.emit("marks", [
        { kind: "circle", area: [0, 0, 40, 20], text: "Save" },
        { kind: "arrow", area: [100, 100, 40, 20], text: "Cancel" },
      ]);
      expect(root.querySelectorAll(".mark:not(.bye)").length).toBe(2);
      const marks = root.querySelectorAll<HTMLElement>(".note-m:not(.bye)");
      expect([...marks].map((m) => m.className)).toEqual(["note-m note-circle", "note-m note-arrow"]);
      expect(marks[1].querySelector("svg")).toBeTruthy();
      expect([...root.querySelectorAll(".note-l:not(.bye)")].map((l) => l.textContent)).toEqual(["Save", "Cancel"]);
      vi.advanceTimersByTime(10_001);
      expect(root.querySelectorAll(".note-m:not(.bye)").length).toBe(0);
      expect(root.querySelectorAll(".mark:not(.bye)").length).toBe(2);
      vi.advanceTimersByTime(10_000);
      expect(root.querySelectorAll(".mark:not(.bye)").length).toBe(0);
      fake.emit("marks", [{ kind: "box", area: [0, 0, 4, 4] }]);
      fake.emit("marks", null);
      expect(root.querySelectorAll(".note-m:not(.bye)").length).toBe(0);
    } finally {
      ov.destroy();
      vi.useRealTimers();
    }
  });

  it("a resent marks list without one mark only removes it: no new animation, the 10 s timer keeps running", async () => {
    vi.useFakeTimers();
    const { fake, root, ov } = await mount();
    try {
      const a = { kind: "box", area: [0, 0, 40, 20], text: "Save" }, b = { kind: "circle", area: [50, 0, 40, 20], text: "Send" };
      const c = { kind: "underline", area: [100, 0, 40, 20] };
      fake.emit("marks", [a, b, c]);
      const kept = root.querySelectorAll(".note-m:not(.bye)")[0];
      vi.advanceTimersByTime(6000);
      fake.emit("marks", [a, c]);
      expect([...root.querySelectorAll(".note-m:not(.bye)")].map((m) => m.className)).toEqual(["note-m note-box", "note-m note-underline"]);
      expect(root.querySelector(".note-m:not(.bye)")).toBe(kept);
      expect([...root.querySelectorAll(".note-l:not(.bye)")].map((l) => l.textContent)).toEqual(["Save"]);
      vi.advanceTimersByTime(4001);
      expect(root.querySelectorAll(".note-m:not(.bye)").length).toBe(0);
      fake.emit("marks", [a]);
      fake.emit("marks", [a, b]); // a new mark: all replaced, timer starts again
      expect(root.querySelector(".note-m:not(.bye)")).not.toBe(kept);
      vi.advanceTimersByTime(9000);
      expect(root.querySelectorAll(".note-m:not(.bye)").length).toBe(2);
    } finally {
      ov.destroy();
      vi.useRealTimers();
    }
  });

  it("the pill says it is dictating, why the words wait, and goes when it ends", async () => {
    const { fake, root, ov } = await mount();
    try {
      const pill = root.querySelector<HTMLElement>(".ctl-pill")!;
      fake.emit("dictation", { on: true, text: "" });
      expect(pill.classList.contains("on")).toBe(true);
      expect(pill.textContent).toBe('Dictating · say "stop dictation" to end');
      fake.emit("dictation", { on: false, text: "Waiting: Chrome is in front. It goes on in Notepad" });
      expect(pill.textContent).toContain("Waiting: Chrome");
      fake.emit("dictation", { on: false, text: "" });
      expect(pill.classList.contains("on")).toBe(false);
    } finally {
      ov.destroy();
    }
  });

  it("the pill says what goes to which AI, and the control text wins while it acts", async () => {
    const { fake, root, ov } = await mount();
    try {
      const pill = root.querySelector<HTMLElement>(".ctl-pill")!;
      fake.emit("sending", { text: "Window to Claude" });
      expect(pill.classList.contains("on")).toBe(true);
      expect(pill.textContent).toBe("Window to Claude");
      fake.emit("control", { on: true, label: "x", area: null });
      await vi.waitFor(() => expect(pill.textContent).toBe("Space Command is in control · Esc or Ctrl+Alt+Backspace to stop"));
      // r41: without "Step back when I move" it takes two presses, and the pill says so.
      const { invoke } = await import("../shared/api");
      await invoke("set", { path: "control.takeover", value: false });
      await vi.waitFor(() => expect(pill.textContent).toBe("Space Command is in control · Esc Esc or Ctrl+Alt+Backspace to stop"));
      await invoke("set", { path: "control.takeover", value: true });
      fake.emit("reply", { id: "s1", text: "Done", done: true });
      fake.emit("control", { on: false, label: "", area: null });
      // The control stays seen for 600 ms, and while a task runs: the bar's tests above left the sample app one.
      await vi.waitFor(() => expect(pill.classList.contains("on")).toBe(false), 6000);
    } finally {
      ov.destroy();
    }
  });
});

it("a new task takes the last one's words away; its own, a pinned reply and an answer beside it stay", async () => {
  const { fake } = await import("../shared/api"), { mountOverlay } = await import("./overlay");
  const root = document.createElement("div");
  document.body.append(root);
  const ov = mountOverlay(root, { toLocal: (r) => r, hot: () => {} });
  const cap = root.querySelector<HTMLElement>(".cap")!, leaves = () => cap.classList.contains("out");
  const step = (id: string, n: number) => fake.emit("task", { id, title: "T", status: "running", step: n, steps: 3, detail: "Working" });
  const say = (id: string) => fake.emit("reply", { id, text: "Form finished for 10 rows.", done: true });
  await vi.waitFor(() => (say("n1"), expect(cap.classList.contains("in")).toBe(true)));
  step("n1", 1);
  expect(leaves()).toBe(false);
  step("n2", 1);
  expect(leaves()).toBe(true);
  say("beside"); // asked while the task runs
  step("n2", 2);
  expect(leaves()).toBe(false);
  cap.querySelector<HTMLElement>('[data-a="pin"]')!.click();
  step("n3", 1);
  expect(leaves()).toBe(false);
  ov.destroy();
});

it("a failure is told in the person's language under the ship too, also when its English words streamed first", async () => {
  const { fake } = await import("../shared/api"), { mountOverlay } = await import("./overlay"), { use } = await import("../lang");
  const text = 'I can\'t think yet: no AI is chosen. Short commands like "scroll down" work now. Choose one in Connections, AI models.';
  const root = document.createElement("div");
  document.body.append(root);
  const ov = mountOverlay(root, { toLocal: (r) => r, hot: () => {} });
  const words = () => [...root.querySelectorAll(".cap .w")].map((w) => w.textContent).join(" ");
  await vi.waitFor(() => (fake.emit("reply", { id: "de1", text, done: false }), expect(words()).toBe(text)));
  use("de", { [text]: "Noch keine KI gewählt." });
  fake.emit("reply", { id: "de1", text, done: true, next: { line: "", button: "", action: "connections/model" } });
  expect(words()).toBe("Noch keine KI gewählt.");
  use("en", {});
  ov.destroy();
});
