import { invoke } from "./invoke";

export const copyText = (text: string) => invoke<void>("copy_text", { text }, () => navigator.clipboard.writeText(text));
