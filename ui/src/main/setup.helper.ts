import { screen } from "@testing-library/react";
import type { UserEvent } from "@testing-library/user-event";

/** From the first page of setup to "Choose an AI": past "Try it" and "Access". */
export async function toAI(user: UserEvent) {
  for (let i = 0; i < 2; i++) await user.click(await screen.findByRole("button", { name: "Continue" }));
}
