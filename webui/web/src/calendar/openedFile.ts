import { useSyncExternalStore } from 'react';
import { tr } from '../core/language';

/** As on the server (format/received.rs). */
export const LARGEST_ICS = 2 * 1024 * 1024;

/** The .ics opened from the device, until its appointments are closed: it survives the sign-in. */
let opened: File | null = null;
const listeners = new Set<() => void>();
export function openFile(file: File | null) {
  opened = file;
  listeners.forEach((f) => f());
}
const subscribe = (f: () => void) => {
  listeners.add(f);
  return () => void listeners.delete(f);
};
export const openedFile = () => opened;
export const useOpenedFile = () => useSyncExternalStore(subscribe, openedFile, () => null);

/** The files the system opens with the installed page: `file_handlers` in the manifest. Only Chrome and Edge, on a computer. */
export type Launched = (p: { files?: readonly { getFile?: () => Promise<File> }[] }) => void;
interface LaunchQueue {
  setConsumer(f: Launched): void;
}
export function followOpenedFiles(queue = (window as { launchQueue?: LaunchQueue }).launchQueue) {
  queue?.setConsumer((p) => {
    const file = p.files?.[0]?.getFile?.();
    file?.then(openFile).catch((e: unknown) => console.info('file not opened', e));
  });
}

/** Its text. Old programs don't write UTF-8: then each byte is a character, as on the server for the attached ones. */
export async function textOf(file: Pick<Blob, 'size' | 'arrayBuffer'>): Promise<string> {
  if (file.size > LARGEST_ICS) throw new Error(tr`Questo file è troppo grande per essere un evento.`);
  const bytes = await file.arrayBuffer();
  try {
    return new TextDecoder('utf-8', { fatal: true }).decode(bytes);
  } catch {
    return new TextDecoder('windows-1252').decode(bytes);
  }
}
