import { dropFiles, keptFiles } from './files';
import { offlineRoom } from './settings';
import { dropBodies, readAll, copyStore, type Size } from './store';

export interface Usage {
  messages: number;
  files: number;
}
/** How much the copy takes, in bytes. */
export async function usage(): Promise<Usage> {
  const sum = (l: { size: number }[]) => l.reduce((n, x) => n + x.size, 0);
  const [messages, files] = await Promise.all([readAll<Size>('sizes'), keptFiles()]);
  return { messages: sum(messages), files: sum(files) };
}
/** What can still be added before reaching the room chosen in the settings. */
export const roomLeft = async (): Promise<number> => {
  const u = await usage();
  return offlineRoom() - u.messages - u.files;
};

/** What to give up when there is too much: the oldest messages, and the attachments opened longest ago. */
export function tooMuch<T extends Size>(l: T[], room: number): T[] {
  let over = l.reduce((n, x) => n + x.size, 0) - room;
  return [...l].sort((a, b) => a.at - b.at).filter((x) => over > 0 && ((over -= x.size), true));
}
export async function trim(): Promise<void> {
  const keys = await copyStore()
    .keys('sizes')
    .catch((): string[] => []);
  const [sizes, files] = await Promise.all([readAll<Size>('sizes'), keptFiles()]);
  const all = [
    ...sizes.map((s, i) => ({ ...s, body: keys[i]! })),
    ...files.map((f) => ({ size: f.size, at: f.at, file: f.url })),
  ];
  const out = tooMuch(all, offlineRoom());
  await Promise.all([
    dropBodies(out.flatMap((x) => ('body' in x ? [x.body] : []))),
    dropFiles(out.flatMap((x) => ('file' in x ? [x.file] : []))),
  ]);
}
