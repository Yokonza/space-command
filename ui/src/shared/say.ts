// "What can I say?": the one list, core/src/say.json, which Hands' answer uses too. `edit` ones go to the box first:
// they name a program you may want to change, or they close something. `ai` ones need the AI.
import list from "../../../core/src/say.json";

export type Order = { say: string; edit?: boolean; ai?: boolean };
export const ORDERS: { kind: string; orders: Order[] }[] = list;
