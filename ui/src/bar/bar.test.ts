describe("bar after a failure", () => {
  it("shows the reason once: as the answer, not again as the status", async () => {
    document.body.innerHTML = `<div class="bar"><input id="q"/><div class="modes"><button data-v="ask"></button></div><button id="say"></button><button id="mic"></button><button id="send"></button><button id="stop" hidden></button><div class="queue"></div><ol class="steps"></ol><div class="note"></div><div class="answer"></div><div class="cards"></div></div>`;
    globalThis.ResizeObserver ??= class { observe() {} unobserve() {} disconnect() {} } as never;
    const { mountBar } = await import("./bar");
    const { fake } = await import("../shared/api");
    mountBar();
    const why = "Could not reach the AI: error sending request";
    // The app's order (run.rs `fail` and `finish`): the reply, then the failed task with the same reason.
    fake.emit("reply", { id: "f1", text: why, done: true });
    fake.emit("task", { id: "f1", title: "T", status: "failed", step: 0, steps: 1, detail: why });
    const shown = document.querySelector(".bar")!.textContent!;
    expect(shown.split(why).length - 1).toBe(1);
    expect(document.querySelector(".answer")!.textContent).toBe(why);
    // Under it the one word of Home and History for this end, not nothing and not another one.
    expect(document.querySelector(".note")!.textContent).toBe("Failed");
    // As the app tells an end whose reason is only in the reply (run.rs `close_task`).
    fake.emit("reply", { id: "f2", text: "I found no Discord on this PC.", done: true });
    fake.emit("task", { id: "f2", title: "T", status: "failed", step: 1, steps: 1, detail: "", outcome: "Partial" });
    expect(document.querySelector(".note")!.textContent).toBe("Failed");
  });
});

it("letters typed while the bar's page still loads stay, and the next one goes on after them", async () => {
  const { mountBar } = await import("./bar");
  const mounted = (typed: string) => {
    document.body.innerHTML = `<div class="bar"><input id="q"/><div class="modes"><button data-v="ask"></button></div><button id="say"></button><button id="mic"></button><button id="send"></button><button id="stop" hidden></button><div class="queue"></div><ol class="steps"></ol><div class="note"></div><div class="answer"></div><div class="cards"></div></div>`;
    localStorage.setItem("sc.bar.draft", "an old draft");
    const q = document.querySelector<HTMLInputElement>("#q")!;
    q.value = typed;
    mountBar();
    return [q.value, q.selectionStart, q.selectionEnd];
  };
  expect(mounted("ab")).toEqual(["ab", 2, 2]);
  expect(mounted("")).toEqual(["an old draft", 0, 12]); // as before: selected, so typing replaces it
  localStorage.removeItem("sc.bar.draft");
});

it("a bar whose page loads again has what was typed and the order that runs, and sends nothing by itself", async () => {
  const { mountBar } = await import("./bar");
  const { fake } = await import("../shared/api");
  const real = fake.run.bind(fake) as (cmd: string, args: object) => unknown;
  const run = vi.spyOn(fake, "run").mockImplementation(((cmd: string, args: object) => {
    // What the app does (main.rs `tell_standing`): the page listens, so it hears what stands.
    if (cmd === "page_ready") fake.emit("task", { id: "r1", title: "T", status: "running", step: 2, steps: 3, detail: "Open Notepad" });
    return real(cmd, args);
  }) as never);
  document.body.innerHTML = `<div class="bar"><input id="q"/><div class="modes"><button data-v="ask"></button></div><button id="say"></button><button id="mic"></button><button id="send"></button><button id="stop" hidden></button><div class="queue"></div><ol class="steps"></ol><div class="note"></div><div class="answer"></div><div class="cards"></div></div>`;
  localStorage.setItem("sc.bar.draft", "half a sen");
  mountBar();
  await vi.waitFor(() => expect(document.querySelector(".steps")!.textContent).toContain("Open Notepad"));
  expect(document.querySelector<HTMLInputElement>("#q")!.value).toBe("half a sen");
  expect(document.querySelector<HTMLButtonElement>("#stop")!.hidden).toBe(false);
  expect(run.mock.calls.map(([c]) => c)).not.toContain("ask");
  localStorage.removeItem("sc.bar.draft");
  run.mockRestore();
});
