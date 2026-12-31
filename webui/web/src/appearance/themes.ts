import type { Preferences } from '../../../shared/types';
import { tr } from '../core/language';

export type Theme = Exclude<Preferences['theme'], 'system'>;

/** The real colours are in the style sheet ([data-tema]): here the base, light or dark, and the swatch (background, box, accent). */
export const THEMES: Record<Theme, { base: 'light' | 'dark'; swatch: [string, string, string]; name: () => string }> = {
  light: { base: 'light', swatch: ['#f2f3f7', '#ffffff', '#0a64f0'], name: () => tr`Chiaro` },
  white: { base: 'light', swatch: ['#ffffff', '#ffffff', '#0a64f0'], name: () => tr`Bianco` },
  sepia: { base: 'light', swatch: ['#efe6d3', '#fbf5e6', '#8a5a1c'], name: () => tr`Seppia` },
  dark: { base: 'dark', swatch: ['#000000', '#1a1b1f', '#6aa8ff'], name: () => tr`Scuro` },
  amoled: { base: 'dark', swatch: ['#000000', '#000000', '#6aa8ff'], name: () => 'AMOLED' },
  gray: { base: 'dark', swatch: ['#1b1b1f', '#26262b', '#a8c7fa'], name: () => tr`Grigio scuro` },
  darcula: { base: 'dark', swatch: ['#2b2b2b', '#3c3f41', '#6ea6dd'], name: () => 'Darcula' },
  dracula: { base: 'dark', swatch: ['#21222c', '#282a36', '#bd93f9'], name: () => 'Dracula' },
  nord: { base: 'dark', swatch: ['#272c36', '#2e3440', '#88c0d0'], name: () => 'Nord' },
};
