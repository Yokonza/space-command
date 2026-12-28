import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import { invoke } from "../shared/api";
import { FailNote } from "./pages/Connections";

const full = { done: 0, total: 9, status: "failed" as const, message: "Not enough room: this model needs 6.0 GB free on drive D:, but only 0.5 GB is free. Choose another folder or free up some space." };

describe("r34a: a download with too little room", () => {
  it("says both numbers, offers another folder and deletes what was downloaded", async () => {
    await invoke("download", { id: "qwen3.5-2b" });
    render(<FailNote dl={full} id="qwen3.5-2b" />);
    expect(screen.getByRole("alert")).toHaveTextContent("needs 6.0 GB free on drive D:, but only 0.5 GB is free");
    expect(screen.getByRole("button", { name: "Choose another folder" })).toBeInTheDocument();
    await userEvent.setup().click(screen.getByRole("button", { name: "Delete what was downloaded" }));
    expect((await invoke("state", {}))?.downloads?.["qwen3.5-2b"]).toBeUndefined();
  });
  it("other failures offer neither", () => {
    render(<FailNote dl={{ ...full, message: "the network dropped" }} id="x" />);
    expect(screen.queryByRole("button", { name: "Choose another folder" })).toBeNull();
  });
});
