// Every address of the server, in the order they are shown. A test compares this list with the routes in ../src.
import { access } from './paths/access.mjs';
import { assistants } from './paths/assistants.mjs';
import { mail } from './paths/mail.mjs';
import { services } from './paths/services.mjs';
import { writing } from './paths/writing.mjs';

/**
 * [method, path, summary, details]. Details: `why` (more words), `q` (query), `p` (path), `body` (JSON), `form` (multipart), `raw`,
 * `res` (JSON answer), `file` (another type of answer), `err` (codes beyond the usual ones), `open` (no sign-in needed),
 * `who` ('manager' or 'owner'), `dry` (a GET that the page must not run: it changes something, or never ends).
 */
export const groups = [...access, ...mail, ...writing, ...services, ...assistants];
