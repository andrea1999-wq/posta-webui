import type { Preferences } from '../../../shared/types';
import { tr } from '../core/language';

export type Tema = Exclude<Preferences['theme'], 'system'>;

/** The real colours are in the style sheet ([data-tema]): here the base, light or dark, and the swatch (background, box, accent). */
export const TEMI: Record<Tema, { base: 'light' | 'dark'; campione: [string, string, string]; nome: () => string }> = {
  light: { base: 'light', campione: ['#f2f3f7', '#ffffff', '#0a64f0'], nome: () => tr`Chiaro` },
  white: { base: 'light', campione: ['#ffffff', '#ffffff', '#0a64f0'], nome: () => tr`Bianco` },
  sepia: { base: 'light', campione: ['#efe6d3', '#fbf5e6', '#8a5a1c'], nome: () => tr`Seppia` },
  dark: { base: 'dark', campione: ['#000000', '#1a1b1f', '#6aa8ff'], nome: () => tr`Scuro` },
  amoled: { base: 'dark', campione: ['#000000', '#000000', '#6aa8ff'], nome: () => 'AMOLED' },
  gray: { base: 'dark', campione: ['#1b1b1f', '#26262b', '#a8c7fa'], nome: () => tr`Grigio scuro` },
  darcula: { base: 'dark', campione: ['#2b2b2b', '#3c3f41', '#6ea6dd'], nome: () => 'Darcula' },
  dracula: { base: 'dark', campione: ['#21222c', '#282a36', '#bd93f9'], nome: () => 'Dracula' },
  nord: { base: 'dark', campione: ['#272c36', '#2e3440', '#88c0d0'], nome: () => 'Nord' },
};
