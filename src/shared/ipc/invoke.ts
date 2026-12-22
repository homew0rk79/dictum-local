import { invoke as nativeInvoke, type InvokeArgs } from "@tauri-apps/api/core";
import { listen as nativeListen, type EventCallback, type Options } from "@tauri-apps/api/event";

export const isTauri = () => "__TAURI_INTERNALS__" in window;

export async function invoke<T>(command: string, args: InvokeArgs | undefined, fallback: () => T | Promise<T>): Promise<T> {
  return isTauri() ? nativeInvoke<T>(command, args) : fallback();
}

export async function listen<T>(event: string, handler: EventCallback<T>, options?: Options) {
  return isTauri() ? nativeListen(event, handler, options) : () => undefined;
}
