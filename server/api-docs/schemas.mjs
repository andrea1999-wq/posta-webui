// The shapes of the data, in the order they are shown: each one is written in the file of its subject.
import { messages } from './schemas/mail.mjs';
import { rest } from './schemas/server.mjs';
import { preferences } from './schemas/settings.mjs';

export * from './schemas/shapes.mjs';
export const schemas = { ...preferences, ...messages, ...rest };
