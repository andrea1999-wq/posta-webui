import type { Sound } from '../../../shared/types';
import { tr } from './language';

/** In the order they are offered. The files are in web/public/sounds, made by scripts/sounds.py. */
export const SOUNDS: [Sound, string][] = [
  ['bell', tr`Campanella`],
  ['chime', tr`Rintocchi`],
  ['drop', tr`Goccia`],
  ['marimba', tr`Marimba`],
  ['knock', tr`Bussata`],
  ['pop', tr`Bolla`],
  ['none', tr`Nessun suono`],
];
export const isSound = (s: unknown): s is Sound => SOUNDS.some(([k]) => k === s);

let now: HTMLAudioElement | null = null;
/** False if it couldn't be heard: a browser keeps quiet a page nobody has touched yet. */
export async function playSound(sound: Sound): Promise<boolean> {
  now?.pause();
  now = null;
  if (sound === 'none') return true;
  const a = new Audio(`/sounds/${sound}.wav`);
  now = a;
  // Let go once over: nothing stays in memory between a message and the next.
  a.onended = () => void (now === a && (now = null));
  return a.play().then(() => true, () => false);
}
