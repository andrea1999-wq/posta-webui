# Posta API

**English** · [Italiano](README.it.md)

The API of the Posta server: the same one used by the website and by the Android and PC apps.

**Signing in.** `POST /auth/password/login` gives a session cookie: `__Host-posta` over HTTPS, `posta` without. It lasts 30 days from the last use, 90 at most.

**The `x-posta: 1` header** is needed in every request that changes something (POST, PUT, DELETE): without it the answer is 403. Another site can't add it.

**Language.** `x-lingua: it`, `en` or `de` chooses the language of the messages.

**Errors.** Always JSON with `error`, a text that can be shown. Times are ISO 8601 in UTC, unless stated otherwise.

**Careful.** It's made for Posta's own programs and may change from one version to the next. To connect an assistant there is `/mcp`.

The same description, in OpenAPI format: [`en.json`](../../server/src/openapi/en.json), to open with Swagger, Postman and the like. Inside Posta it is in Settings, Assistants, "API documentation", where the calls that only read can also be tried.

- [Sign-in](#sign-in): Signing in and out. Whoever signs in gets the session cookie.
- [User and preferences](#user-and-preferences): Who I am and how I want Posta.
- [Security](#security): Password, two-step verification, passkeys and devices.
- [Mailboxes](#mailboxes): The connected mailboxes, with a password or from Google’s and Microsoft’s site.
- [Reading mail](#reading-mail): Folders, lists, search, messages and attachments.
- [Tidying up](#tidying-up): Marking, moving, deleting, subscriptions, spam, categories and rules.
- [Writing and sending](#writing-and-sending): Sending, drafts, outbox, reading pixel and big files.
- [Signatures](#signatures): Signatures with a name, for all the mailboxes or a single one. Which to use is chosen in the preferences (`signatureUse`).
- [Ready-made replies and absences](#ready-made-replies-and-absences): Texts to put in a message, the automatic answer of whoever is away and messages waiting for an answer.
- [Export and import](#export-and-import): A mailbox in a file, and back: a ZIP with one MBOX per folder.
- [Images and tracking pixels](#images-and-tracking-pixels): Whose images are shown and who may know when a message is opened.
- [Calendars](#calendars): CalDAV, read-only iCal addresses and Google.
- [Alerts and live updates](#alerts-and-live-updates): Browser notifications, the apps’ channel and the page’s WebSocket.
- [Assistants (MCP)](#assistants-mcp): Claude, ChatGPT and other programs that use Posta with a token: a key created by hand, or the permission they ask for by themselves (OAuth).
- [Managing the server](#managing-the-server): Users, invitations, limits, Google and Microsoft sign-in, version. Only for whoever manages it.
- [Other](#other): Health, this description and public pages.
- [Assistants that connect by themselves](#assistants-that-connect-by-themselves): ChatGPT, Claude and the others ask for the permission with OAuth 2.1, as the MCP specification wants: they register, send the user to Posta to say yes, and collect a token for `/mcp`.
- [Data shapes](#data-shapes)

## Sign-in

Signing in and out. Whoever signs in gets the session cookie.

### How one can sign in

`GET /auth/methods`

No sign-in needed.

**Get**: { password: boolean; registration: boolean; registrationCode: boolean; passkey: boolean; oidc: { label: string } or null; dev: boolean }

### Sign in with name and password

`POST /auth/password/login`

With two-step verification on, the first answer is 401 with `totpRequired`: try again adding `code`. Too many mistakes lock the caller out for longer and longer (429).

No sign-in needed.

**Send**

| Field | Type | What it is |
|---|---|---|
| `username` | string |  |
| `password` | string |  |
| `code` (optional) | string | Two-step verification code, or a recovery code. |

**Get**: [Ok](#ok)

**Errors**: 400, 401, 403, 429

### Create a user

`POST /auth/password/register`

No sign-in needed.

**Send**

| Field | Type | What it is |
|---|---|---|
| `username` | string |  |
| `password` | string |  |
| `code` (optional) | string | Startup code, for the first user. |

**Get**: [Ok](#ok)

**Errors**: 400, 403, 409, 429

### Sign out of this device

`POST /auth/logout`

No sign-in needed.

**Get**: { redirect: string }

**Errors**: 403

### Start signing in with a passkey

`POST /auth/passkey/start`

No sign-in needed.

**Get**: { challenge: string; rpId: string }

**Errors**: 403

### Sign in with the passkey

`POST /auth/passkey/login`

The values come from WebAuthn, in base64url.

No sign-in needed.

**Send**

| Field | Type | What it is |
|---|---|---|
| `id` | string |  |
| `clientData` | string |  |
| `authenticatorData` | string |  |
| `signature` | string |  |
| `userHandle` (optional) | string or null |  |

**Get**: [Ok](#ok)

**Errors**: 400, 401, 403, 429

### Code to connect an app

`POST /auth/app/code`

**Send**

| Field | Type | What it is |
|---|---|---|
| `challenge` | string | SHA-256 of the app’s secret, in base64url (PKCE). |

**Get**: { code: string }

**Errors**: 400, 401, 403

### The app signs in with the code

`POST /auth/app/token`

No sign-in needed.

**Send**

| Field | Type | What it is |
|---|---|---|
| `code` | string |  |
| `verifier` | string |  |

**Get**: [Ok](#ok)

**Errors**: 400, 401, 403, 429

### Look at an invitation

`POST /auth/invite`

No sign-in needed.

**Send**

| Field | Type | What it is |
|---|---|---|
| `code` | string |  |

**Get**: { username: string or null; expiresAt: string }

**Errors**: 400, 403, 404, 429

### Accept an invitation

`POST /auth/invite/accept`

No sign-in needed.

**Send**

| Field | Type | What it is |
|---|---|---|
| `code` | string |  |
| `username` (optional) | string |  |
| `password` | string |  |

**Get**: [Ok](#ok)

**Errors**: 400, 403, 404, 409, 429

### Return from Google or Microsoft

`GET /auth/{provider}/ritorno`

The browser lands here after signing in on their site: not to be called by hand.

No sign-in needed.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `provider` | `google`, `microsoft` | The service. |
| `state` (optional) | string |  |
| `code` (optional) | string |  |
| `error` (optional) | string |  |
| `error_description` (optional) | string |  |

**Get**: `text/html`

**Errors**: 400

### Confirm whose mailbox it is

`POST /auth/{provider}/ritorno`

Sent by the question "Whose Posta is this?".

No sign-in needed.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `provider` | `google`, `microsoft` | The service. |

**Send**

| Field | Type | What it is |
|---|---|---|
| `state` | string |  |
| `code` | string |  |

**Get**: `text/html`

**Errors**: 400

### Sign in without a password (development only)

`GET /auth/dev-login`

It only exists with `POSTA_DEVELOPMENT`: on a real server it answers 404.

No sign-in needed.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `user` (optional) | string |  |

**Errors**: 400, 403, 404

## User and preferences

Who I am and how I want Posta.

### Who I am

`GET /api/me`

The first call to make: it tells whether the session is valid (401 if not), the preferences and the role.

**Get**: [Me](#me)

**Errors**: 401

### Save the preferences

`PUT /api/preferences`

Send them all: a missing field goes back to its default.

**Send**: [Preferences](#preferences)

**Get**: [Preferences](#preferences)

**Errors**: 400, 401, 403

## Security

Password, two-step verification, passkeys and devices.

### Change the password

`PUT /api/password`

Closes the other devices and removes passkeys and assistants.

**Send**

| Field | Type | What it is |
|---|---|---|
| `current` | string |  |
| `next` | string |  |

**Get**: [Ok](#ok)

**Errors**: 400, 401, 403, 429

### State of two-step verification

`GET /api/2fa`

**Get**: { enabled: boolean; recoveryCodes: integer }

**Errors**: 401

### Prepare two-step verification

`POST /api/2fa/setup`

**Send**

| Field | Type | What it is |
|---|---|---|
| `password` | string |  |

**Get**: { secret: string; uri: string; qr: string }

**Errors**: 400, 401, 403, 429

### Turn it on with the first code

`POST /api/2fa/enable`

**Send**

| Field | Type | What it is |
|---|---|---|
| `code` | string |  |

**Get**: { recoveryCodes: list of string }

**Errors**: 400, 401, 403, 429

### Turn it off

`POST /api/2fa/disable`

**Send**

| Field | Type | What it is |
|---|---|---|
| `password` | string |  |
| `code` | string |  |

**Get**: [Ok](#ok)

**Errors**: 400, 401, 403, 429

### The passkeys

`GET /api/passkeys`

**Get**: [Passkeys](#passkeys)

**Errors**: 401

### Save the passkey

`POST /api/passkeys`

**Send**

| Field | Type | What it is |
|---|---|---|
| `name` | string |  |
| `id` | string |  |
| `clientData` | string |  |
| `authenticatorData` | string |  |
| `publicKey` | string |  |
| `alg` | `-7`, `-257` |  |

**Get**: [Passkeys](#passkeys)

**Errors**: 400, 401, 403, 409

### Start a new passkey

`POST /api/passkeys/start`

**Send**

| Field | Type | What it is |
|---|---|---|
| `password` | string |  |
| `code` (optional) | string |  |

**Get**: { challenge: string; rpId: string; userId: string; userName: string; exclude: list of string }

**Errors**: 400, 401, 403, 429

### Remove a passkey

`DELETE /api/passkeys/{id}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Passkey id. |

**Get**: [Passkeys](#passkeys)

**Errors**: 401, 403, 404

### The connected devices

`GET /api/sessions`

**Get**: list of [Session](#session)

**Errors**: 401

### Disconnect a device

`DELETE /api/sessions/{id}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Session id. |

**Get**: [Ok](#ok)

**Errors**: 401, 403, 404

### Disconnect all the others

`POST /api/sessions/revoke-others`

**Get**: { closed: integer }

**Errors**: 401, 403

### Recent activity

`GET /api/security-events`

The latest 100: sign-ins, failed attempts and security changes.

**Get**: list of [SecurityEvent](#securityevent)

**Errors**: 401

## Mailboxes

The connected mailboxes, with a password or from Google’s and Microsoft’s site.

### My mailboxes

`GET /api/accounts`

Passwords never come back. The `id` is needed in almost every other call, as `accountId`.

**Get**: list of [Account](#account)

**Errors**: 401

### Add a mailbox

`POST /api/accounts`

It tries IMAP and SMTP before saving. Beyond the user’s limit it answers 403.

**Send**: [AccountInput](#accountinput)

**Get**: [Account](#account)

**Errors**: 400, 401, 403, 502

### Change a mailbox

`PUT /api/accounts/{id}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Mailbox id. |

**Send**: [AccountInput](#accountinput)

**Get**: [Account](#account)

**Errors**: 400, 401, 403, 404, 502

### Remove a mailbox

`DELETE /api/accounts/{id}`

From Posta, not from the service: the messages stay where they are. 409 if it still has messages in the outbox.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Mailbox id. |

**Get**: [Ok](#ok)

**Errors**: 401, 403, 404, 409

### The sound of its new mail

`PUT /api/accounts/{id}/sound`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Mailbox id. |

**Send**

| Field | Type | What it is |
|---|---|---|
| `sound` | string | As in `accountSounds`; empty for the device’s. |

**Get**: [Preferences](#preferences)

**Errors**: 400, 401, 403, 404

### Try the settings without saving

`POST /api/accounts/test`

**Send**

| Field | Type | What it is |
|---|---|---|
| `account` | [AccountInput](#accountinput) |  |
| `id` (optional) | string or null | A saved mailbox, to use its password. |

**Get**: [Ok](#ok)

**Errors**: 400, 401, 403, 404, 502

### Find the servers from the address

`POST /api/accounts/discover`

**Send**

| Field | Type | What it is |
|---|---|---|
| `email` | string |  |

**Get**: { found: [DiscoveredServers](#discoveredservers) or null }

**Errors**: 400, 401, 403, 429

### Connect through Google or Microsoft

`POST /api/oauth/{provider}/start`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `provider` | `google`, `microsoft` | The service. |

**Send**

| Field | Type | What it is |
|---|---|---|
| `email` (optional) | string |  |
| `displayName` (optional) | string |  |
| `color` (optional) | string | Required for a mailbox. |
| `calendar` (optional) | boolean | The calendars instead of the mail (Google only). |
| `files` (optional) | boolean | Drive or OneDrive. |

**Get**: { id: string; url: string }

**Errors**: 400, 401, 403, 404

### How the connection is going

`GET /api/oauth/{provider}/start/{id}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `provider` | `google`, `microsoft` | The service. |
| `id` | string | The one given by start. |

**Get**: { state: `wait`, `done`, `error`; accountId?: string; warning?: string or null; error?: string }

**Errors**: 401, 404

## Reading mail

Folders, lists, search, messages and attachments.

### The folders of every mailbox

`GET /api/folders`

**Get**: list of [AccountFolders](#accountfolders)

**Errors**: 401

### List and search

`GET /api/messages`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `accountId` (optional) | string | A single mailbox. Without it, all together. |
| `folder` (optional) | string | `path` of the folder. Without `accountId`: empty for the inbox, or `\Sent`, `\Drafts`, `\Junk`, `\Trash`, `\Flagged`. `\Topic:&lt;id>` for a category. |
| `q` (optional) | string | Search. Filters: `from:` `to:` `cc:` `subject:` `text:` `has:attachment` `is:unread` `after:` `before:` `mailbox:`, in Italian and German too. |
| `unread` (optional) | `1` | Unread only. |
| `cursor` (optional) | string | The one from the previous page. |
| `limit` (optional) | integer |  |
| `quick` (optional) | `1` | Whatever the server already has, at once, with `stale`. |
| `fast` (optional) | `1` | Doesn’t wait for slow mailboxes: they end up in `pending`. |

**Get**: [MessageList](#messagelist)

**Errors**: 400, 401, 404, 409, 502

### Open a message

`GET /api/message`

It doesn’t mark it as read: that’s what /api/messages/actions is for.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `accountId` | string | Mailbox id. |
| `folder` | string | `path` of the folder. |
| `uid` | integer |  |
| `uidValidity` | string |  |
| `remote` (optional) | `0`, `1` | External images: 1 loads them, 0 doesn’t. Without it, the preferences decide. |
| `pixel` (optional) | `1` | This time tracking pixels pass too. |

**Get**: [MessageDetail](#messagedetail)

**Errors**: 400, 401, 404, 409, 502, 504

### A message to keep on the device

`GET /api/offline/message`

Like /api/message, but it doesn’t count as opened: no external images, and Posta learns nothing from it.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `accountId` | string | Mailbox id. |
| `folder` | string | `path` of the folder. |
| `uid` | integer |  |
| `uidValidity` | string |  |

**Get**: [MessageDetail](#messagedetail)

**Errors**: 400, 401, 404, 409, 502, 504

### Check for viruses and fraud

`POST /api/message/check`

**Send**: [MessageRef](#messageref) + { once?: boolean }

**Get**: [MessageCheck](#messagecheck)

**Errors**: 400, 401, 403, 404, 409, 502, 504

### Report a wrong warning

`POST /api/message/check/wrong`

It holds for this message and its attachments, in other messages too. A model learns from each user’s reports and lowers similar warnings, only if the sender is verified; it never excuses a known virus by itself.

**Send**: [MessageRef](#messageref) + { wrong: boolean }

**Get**: [MessageCheck](#messagecheck)

**Errors**: 400, 401, 403, 404, 409, 429, 502, 504

### Read an attached message

`GET /api/eml`

An .eml attachment, opened like any other message.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `accountId` | string | Mailbox id. |
| `folder` | string | `path` of the folder. |
| `uid` | integer |  |
| `uidValidity` | string |  |
| `index` (optional) | integer | Attachment number (`index` in the message). |
| `part` (optional) | string | Or its part (`part`), for large messages. |
| `inside` (optional) | string | The way down to an attachment of an attached message. |
| `remote` (optional) | `1` | With external images. |

**Get**: [MessageDetail](#messagedetail)

**Errors**: 400, 401, 404, 409, 502, 504

### Download an attachment

`GET /api/attachment`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `accountId` | string | Mailbox id. |
| `folder` | string | `path` of the folder. |
| `uid` | integer |  |
| `uidValidity` | string |  |
| `index` (optional) | integer | Attachment number (`index` in the message). |
| `part` (optional) | string | Or its part (`part`), for large messages. |
| `inside` (optional) | string | The way down to an attachment of an attached message. |
| `view` (optional) | `pdf` | Shows it in the browser, only if it really is a PDF. |

**Get**: `application/octet-stream`

**Errors**: 400, 401, 404, 409, 415, 502

### Read an attached message

`GET /api/attachment/message`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `accountId` | string | Mailbox id. |
| `folder` | string | `path` of the folder. |
| `uid` | integer |  |
| `uidValidity` | string |  |
| `index` (optional) | integer | Attachment number (`index` in the message). |
| `part` (optional) | string | Or its part (`part`), for large messages. |
| `inside` (optional) | string | The way down to an attachment of an attached message. |
| `remote` (optional) | `1` | Loads external images. |

**Get**: [AttachedMessage](#attachedmessage)

**Errors**: 400, 401, 404, 409, 502, 504

### Read an electronic invoice

`GET /api/attachment/invoice`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `accountId` | string | Mailbox id. |
| `folder` | string | `path` of the folder. |
| `uid` | integer |  |
| `uidValidity` | string |  |
| `index` (optional) | integer | Attachment number (`index` in the message). |
| `part` (optional) | string | Or its part (`part`), for large messages. |
| `inside` (optional) | string | The way down to an attachment of an attached message. |

**Get**: [Invoices](#invoices)

**Errors**: 400, 401, 404, 409, 502

### Download several attachments as a zip

`GET /api/attachments/zip`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `accountId` | string | Mailbox id. |
| `folder` | string | `path` of the folder. |
| `uid` | integer |  |
| `uidValidity` | string |  |
| `all` | string | Attachment numbers, or parts with a leading p (`p2,p3.1`). |
| `name` (optional) | string | The folder inside the zip. |

**Get**: `application/zip`

**Errors**: 400, 401, 404, 409, 502

### Picture of a sender

`GET /api/avatar`

404 if there is none, or if pictures are off in the preferences.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `email` | string |  |
| `v` (optional) | string | The version written in the list (`photo`): it can then be kept for long. |

**Get**: `image/png`

**Errors**: 400, 401, 404

### The latest searches

`GET /api/searches`

**Get**: list of string

**Errors**: 401

### Remember a search

`POST /api/searches`

**Send**

| Field | Type | What it is |
|---|---|---|
| `q` | string |  |

**Get**: list of string

**Errors**: 400, 401, 403

### Forget a search

`POST /api/searches/remove`

**Send**

| Field | Type | What it is |
|---|---|---|
| `q` (optional) | string | Without it, forgets them all. |

**Get**: list of string

**Errors**: 400, 401, 403

## Tidying up

Marking, moving, deleting, subscriptions, spam, categories and rules.

### Do something to one or more messages

`POST /api/messages/actions`

Read, star, move, archive, delete, snooze.

**Send**

| Field | Type | What it is |
|---|---|---|
| `messages` | list of [MessageRef](#messageref) |  |
| `action` | [MessageAction](#messageaction) |  |

**Get**: [ActionResult](#actionresult)

**Errors**: 400, 401, 403, 404, 409, 502

### Mark everything as read

`POST /api/folders/read`

**Send**

| Field | Type | What it is |
|---|---|---|
| `accountId` (optional) | string or null |  |
| `folder` | string | As in /api/messages, but required: `INBOX` for the inbox. |

**Get**: [ReadAllResult](#readallresult)

**Errors**: 400, 401, 403, 404, 502

### How many starred messages are unread

`GET /api/starred/unread`

**Get**: { unread: integer }

**Errors**: 401

### Rules that star by themselves

`GET /api/star-rules`

**Get**: list of [Rule](#rule)

**Errors**: 401

### Add a rule

`POST /api/star-rules`

**Send**: [RuleInput](#ruleinput) + { existing?: boolean }

**Get**: { rules: list of [Rule](#rule); starred: integer; unreachable: list of string }

**Errors**: 400, 401, 403

### Remove a rule

`DELETE /api/star-rules/{id}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Rule id. |

**Get**: list of [Rule](#rule)

**Errors**: 401, 403

### The categories

`GET /api/topics`

**Get**: [Topics](#topics)

**Errors**: 401

### Add a category

`POST /api/topics`

At most 40.

**Send**: [TopicInput](#topicinput)

**Get**: [Topics](#topics)

**Errors**: 400, 401, 403

### Change name and rules

`PUT /api/topics/{id}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Category id. |

**Send**: [TopicInput](#topicinput)

**Get**: [Topics](#topics)

**Errors**: 400, 401, 403

### Delete a category

`DELETE /api/topics/{id}`

The messages stay where they are.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Category id. |

**Get**: [Topics](#topics)

**Errors**: 401, 403

### Show it in the menu or not

`PUT /api/topics/{id}/menu`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Category id. |

**Send**

| Field | Type | What it is |
|---|---|---|
| `on` | boolean |  |

**Get**: [Topics](#topics)

**Errors**: 400, 401, 403

### Turn categories on or off

`PUT /api/topics/settings`

**Send**

| Field | Type | What it is |
|---|---|---|
| `on` | boolean |  |

**Get**: [Topics](#topics)

**Errors**: 400, 401, 403

### Put the built-in ones back

`POST /api/topics/defaults`

**Get**: [Topics](#topics)

**Errors**: 401, 403

### Say which category a message belongs to

`POST /api/topics/said`

**Send**

| Field | Type | What it is |
|---|---|---|
| `messages` | list of [MessageRef](#messageref) |  |
| `topic` | string or null | null: in none. |
| `sender` (optional) | boolean | From now on everything from that sender. |

**Get**: [Topics](#topics)

**Errors**: 400, 401, 403, 404, 502

### Correct a sender’s group

`POST /api/categories`

The three smart mail groups, not the categories of /api/topics. It holds for that sender; a model learns from the corrections and moves similar messages of others between newsletters and notifications too.

**Send**

| Field | Type | What it is |
|---|---|---|
| `address` | string |  |
| `category` | `person`, `notification`, `newsletter` or null | null: automatic again. |
| `message` (optional) | [MessageRef](#messageref) | The message the correction came from, to learn from that one too. |

**Get**: [Ok](#ok)

**Errors**: 400, 401, 403

### Newsletters and lists I get

`GET /api/subscriptions`

Only from the last 3 months.

**Get**: [Subscriptions](#subscriptions)

**Errors**: 401

### Unsubscribe with one click

`POST /api/message/unsubscribe`

Only if `unsubscribe.kind` is `clic`.

**Send**: [MessageRef](#messageref) + { forged?: boolean }

**Get**: { ok: boolean; host: string }

**Errors**: 400, 401, 403, 404, 409, 429, 502

### Trash the mail of a list

`POST /api/subscriptions/trash`

500 messages at a time: call again until `remaining` is zero.

**Send**

| Field | Type | What it is |
|---|---|---|
| `accountId` | string |  |
| `address` | string |  |

**Get**: { undo: list of [UndoInfo](#undoinfo); moved: integer; remaining: integer }

**Errors**: 400, 401, 403, 404, 502

### How much the spam filter has learnt

`GET /api/spam`

**Get**: [SpamLearned](#spamlearned)

**Errors**: 401

### Make it forget everything

`DELETE /api/spam`

**Get**: [SpamLearned](#spamlearned)

**Errors**: 401, 403

### Make it learn from the mail already there

`POST /api/spam/learn`

**Get**: [SpamLearned](#spamlearned) + { errors: list of { accountId: string; error: string } }

**Errors**: 401, 403, 429

### “Not spam”

`POST /api/not-spam`

**Send**

| Field | Type | What it is |
|---|---|---|
| `messages` | list of [MessageRef](#messageref) |  |

**Get**: [Ok](#ok)

**Errors**: 400, 401, 403, 404, 409, 502

## Writing and sending

Sending, drafts, outbox, reading pixel and big files.

### Send a message

`POST /api/send`

`multipart/form-data`: the message as JSON in the `payload` field, the files in the `files` fields. With `undoSeconds` or `sendAt` it waits in the outbox and can still be stopped.

**Send**

| Field | Type | What it is |
|---|---|---|
| `payload` | [ComposePayload](#composepayload) |  |
| `files` (optional) | list of file |  |

**Get**: [SendResult](#sendresult)

**Errors**: 400, 401, 403, 404, 413, 429, 502

### Save a draft

`POST /api/drafts`

Same format as /api/send.

**Send**

| Field | Type | What it is |
|---|---|---|
| `payload` | [ComposePayload](#composepayload) |  |
| `files` (optional) | list of file |  |

**Get**: [DraftResult](#draftresult)

**Errors**: 400, 401, 403, 404, 413, 502

### How heavy attachments can be

`GET /api/send-limit`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `accountId` | string |  |

**Get**: { files: integer }

**Errors**: 400, 401, 404

### Suggest recipients

`GET /api/recipients`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `q` (optional) | string | The first letters of name or address. |

**Get**: list of [Address](#address)

**Errors**: 400, 401

### Messages in the outbox

`GET /api/outbox`

**Get**: list of [OutboxItem](#outboxitem)

**Errors**: 401

### Throw one away

`DELETE /api/outbox/{id}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Outbox id. |

**Get**: [Ok](#ok)

**Errors**: 401, 403, 410

### Cancel the send and put it back in Drafts

`POST /api/outbox/{id}/cancel`

410: it already left.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Outbox id. |

**Get**: [DraftResult](#draftresult)

**Errors**: 401, 403, 410, 502

### Send now

`POST /api/outbox/{id}/send-now`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Outbox id. |

**Get**: [Ok](#ok)

**Errors**: 401, 403, 410

### Unfinished messages

`GET /api/autosaves`

**Get**: list of { id: string; updatedAt: string; subject: string; to: string }

**Errors**: 401

### Resume one

`GET /api/autosaves/{id}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Autosave id. |

**Get**: [Autosave](#autosave)

**Errors**: 401, 404

### Save an unfinished message

`PUT /api/autosaves/{id}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Chosen by whoever saves: 8 to 64 letters, digits or dashes. |

**Send**: [Autosave](#autosave)

**Get**: { updatedAt: string }

**Errors**: 400, 401, 403

### Throw an unfinished message away

`DELETE /api/autosaves/{id}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Autosave id. |

**Get**: [Ok](#ok)

**Errors**: 401, 403

### Messages sent with the reading pixel

`GET /api/tracked`

**Get**: { messages: list of [TrackedMessage](#trackedmessage) }

**Errors**: 401

### Where that message is in Sent

`GET /api/tracked/open`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `accountId` | string |  |
| `messageId` | string |  |

**Get**: { url: string }

**Errors**: 400, 401, 404, 502

### Stop following it

`POST /api/tracked/forget`

**Send**

| Field | Type | What it is |
|---|---|---|
| `accountId` | string |  |
| `messageId` | string |  |

**Get**: [Ok](#ok)

**Errors**: 400, 401, 403, 404

### The reading pixel’s image

`GET /i/{name}`

Fetched by the recipient’s program: asking for it counts as an opening. The answer is always the same, even if the mark doesn’t exist.

No sign-in needed.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `name` | string | The message’s mark, with `.gif` (or `.htm` for the programs’ bait). |

**Get**: `image/gif`

### Storage for big files

`GET /api/drives`

**Get**: [Drives](#drives)

**Errors**: 401

### Is Google Drive ready?

`GET /api/drives/check`

**Get**: { google: `ok`, `off`, `missing`, `unknown` }

**Errors**: 401

### Disconnect a storage

`DELETE /api/drives/{id}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Storage id. |

**Get**: [Drives](#drives)

**Errors**: 401, 403, 404

### Start uploading a big file

`POST /api/uploads`

**Send**

| Field | Type | What it is |
|---|---|---|
| `driveId` | string |  |
| `name` | string |  |
| `type` (optional) | string |  |
| `size` | integer |  |

**Get**: { id: string; chunk: integer }

**Errors**: 400, 401, 403, 404, 502, 503

### Send a piece

`PUT /api/uploads/{id}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Upload id. |
| `from` | integer | Which byte it starts from. |

**Send**: file

**Get**: { next: integer; url?: string }

**Errors**: 400, 401, 403, 404, 413, 502, 503

### Cancel the upload or delete the file

`DELETE /api/uploads/{id}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Upload id. |

**Get**: [Ok](#ok)

**Errors**: 401, 403, 404, 502, 503

## Signatures

Signatures with a name, for all the mailboxes or a single one. Which to use is chosen in the preferences (`signatureUse`).

### Signatures and templates

`GET /api/signatures`

**Get**: list of [Signature](#signature)

**Errors**: 401

### Add a signature or a template

`POST /api/signatures`

At most 60. Copying one to another mailbox is adding it again with that `accountId`.

**Send**: [SignatureInput](#signatureinput)

**Get**: [Signature](#signature)

**Errors**: 400, 401, 403, 404

### Change a signature, or move it

`PUT /api/signatures/{id}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Signature id. |

**Send**: [SignatureInput](#signatureinput)

**Get**: [Signature](#signature)

**Errors**: 400, 401, 403, 404

### Delete a signature

`DELETE /api/signatures/{id}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Signature id. |

**Get**: [Ok](#ok)

**Errors**: 401, 403, 404

### What is added to what I write

`GET /api/office/mine`

Only those that may apply to this address today; which ones exactly also depends on the recipients.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `accountId` | string | The mailbox one writes from. |

**Get**: { instead: list of string; below: list of string }

**Errors**: 400, 401, 404

### Signatures for everybody and people’s details

`GET /api/office`

Owner and managers only.

**Get**: { signatures: list of [OfficeSignature](#officesignature); people: [OfficePeople](#officepeople) }

**Errors**: 401, 403

### Add a signature for everybody

`POST /api/office/signatures`

Owner and managers only.

At most 50.

**Send**: [OfficeSignature](#officesignature)

**Get**: [OfficeSignature](#officesignature)

**Errors**: 400, 401, 403

### Change a signature for everybody

`PUT /api/office/signatures/{id}`

Owner and managers only.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Signature id. |

**Send**: [OfficeSignature](#officesignature)

**Get**: [OfficeSignature](#officesignature)

**Errors**: 400, 401, 403, 404

### Delete a signature for everybody

`DELETE /api/office/signatures/{id}`

Owner and managers only.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Signature id. |

**Get**: [Ok](#ok)

**Errors**: 401, 403, 404

### Reorder the signatures for everybody

`PUT /api/office/order`

Owner and managers only.

Among those that replace one’s own, the first applies.

**Send**

| Field | Type | What it is |
|---|---|---|
| `ids` | list of string |  |

**Get**: [Ok](#ok)

**Errors**: 400, 401, 403

### Save people’s details

`PUT /api/office/people`

Owner and managers only.

Replaces the whole list; at most 2000.

**Send**

| Field | Type | What it is |
|---|---|---|
| `people` | [OfficePeople](#officepeople) |  |

**Get**: [OfficePeople](#officepeople)

**Errors**: 400, 401, 403

### How a signature comes out for a person

`POST /api/office/preview`

Owner and managers only.

**Send**

| Field | Type | What it is |
|---|---|---|
| `html` | string |  |
| `email` | string |  |

**Get**: { html: string }

**Errors**: 400, 401, 403

### How often the links of the signatures for everybody are followed

`GET /api/office/clicks`

Owner and managers only.

Only numbers: neither who, nor from which message.

**Get**: [OfficeClicks](#officeclicks)

**Errors**: 401, 403

### A counted link of a signature

`GET /c/{token}`

Leads to the page (302) and adds a click to the day.

No sign-in needed.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `token` | string |  |

**Get**: `text/plain`

**Errors**: 404

## Ready-made replies and absences

Texts to put in a message, the automatic answer of whoever is away and messages waiting for an answer.

### My ready-made replies

`GET /api/replies`

**Get**: { own: list of [ReadyReply](#readyreply); shared: list of [ReadyReply](#readyreply) }

**Errors**: 401

### Add a ready-made reply

`POST /api/replies`

At most 200.

**Send**: [ReadyReplyInput](#readyreplyinput)

**Get**: [ReadyReply](#readyreply)

**Errors**: 400, 401, 403

### Change a ready-made reply

`PUT /api/replies/{id}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Reply id. |

**Send**: [ReadyReplyInput](#readyreplyinput)

**Get**: [ReadyReply](#readyreply)

**Errors**: 400, 401, 403, 404

### Delete a ready-made reply

`DELETE /api/replies/{id}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Reply id. |

**Get**: [Ok](#ok)

**Errors**: 401, 403, 404

### The text for this message

`POST /api/replies/{id}/text`

With the details already filled in; where something of the message is missing there is “…”.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Reply id, one’s own or shared. |

**Send**

| Field | Type | What it is |
|---|---|---|
| `accountId` | string |  |
| `to` (optional) | string | The recipients, as in the message. |
| `subject` (optional) | string |  |

**Get**: { html: string; text: string }

**Errors**: 400, 401, 403, 404

### The shared replies

`GET /api/office/replies`

Owner and managers only.

**Get**: { replies: list of [ReadyReply](#readyreply) }

**Errors**: 401, 403

### Share a reply

`POST /api/office/replies`

Owner and managers only.

**Send**: [ReadyReplyInput](#readyreplyinput)

**Get**: [ReadyReply](#readyreply)

**Errors**: 400, 401, 403

### Change a shared reply

`PUT /api/office/replies/{id}`

Owner and managers only.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Reply id. |

**Send**: [ReadyReplyInput](#readyreplyinput)

**Get**: [ReadyReply](#readyreply)

**Errors**: 400, 401, 403, 404

### Delete a shared reply

`DELETE /api/office/replies/{id}`

Owner and managers only.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Reply id. |

**Get**: [Ok](#ok)

**Errors**: 401, 403, 404

### My automatic answer

`GET /api/away`

**Get**: [AwayStatus](#awaystatus)

**Errors**: 401

### Change the automatic answer

`PUT /api/away`

**Send**: [Away](#away)

**Get**: [AwayStatus](#awaystatus)

**Errors**: 400, 401, 403, 404

### The automatic answers decided for others

`GET /api/office/away`

Owner and managers only.

**Get**: { away: list of [OfficeAway](#officeaway) }

**Errors**: 401, 403

### Decide the automatic answers for others

`PUT /api/office/away`

Owner and managers only.

Replaces the whole list; at most 500 addresses.

**Send**

| Field | Type | What it is |
|---|---|---|
| `away` | list of [OfficeAway](#officeaway) |  |

**Get**: { away: list of [OfficeAway](#officeaway) }

**Errors**: 400, 401, 403

### The messages waiting for an answer

`GET /api/awaited`

They are added by sending with `awaitUntil`; whoever answers takes them away.

**Get**: [Awaited](#awaited)

**Errors**: 401

### Wait longer

`PUT /api/awaited/{id}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Id of the wait. |

**Send**

| Field | Type | What it is |
|---|---|---|
| `until` | string |  |

**Get**: [Awaited](#awaited)

**Errors**: 400, 401, 403, 404

### Stop waiting

`DELETE /api/awaited/{id}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Id of the wait. |

**Get**: [Awaited](#awaited)

**Errors**: 401, 403, 404

### The page of that message

`GET /api/awaited/{id}/open`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Id of the wait. |

**Get**: { url: string }

**Errors**: 401, 404, 502

## Export and import

A mailbox in a file, and back: a ZIP with one MBOX per folder.

### How far they are

`GET /api/transfers`

**Get**: list of [Transfer](#transfer)

**Errors**: 401

### Stop one, or forget how it ended

`DELETE /api/transfers/{id}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Its id. |

**Get**: [Ok](#ok)

**Errors**: 401, 403

### The password of the file about to be exported

`POST /api/export`

Optional. It lasts two minutes, for the export with the same `id`.

**Send**

| Field | Type | What it is |
|---|---|---|
| `id` | string |  |
| `password` | string |  |

**Get**: [Ok](#ok)

**Errors**: 400, 401, 403

### Download a mailbox

`GET /api/export`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Chosen by the caller, to follow it in /api/transfers. |
| `accountId` | string |  |
| `folder` (optional) | string | This folder only. |
| `locked` (optional) | `1` | Refuses if the password didn’t arrive. |

**Get**: `application/zip`

**Errors**: 400, 401, 404, 409, 502

### Announce a file to import

`POST /api/import`

**Send**

| Field | Type | What it is |
|---|---|---|
| `name` | string |  |
| `size` | integer |  |

**Get**: { id: string; chunk: integer }

**Errors**: 400, 401, 403, 413

### Send a piece

`PUT /api/import/{id}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | File id. |
| `at` | integer | Which byte it starts from. |

**Send**: file

**Get**: { received: integer }

**Errors**: 400, 401, 403, 404

### Start importing

`POST /api/import/{id}`

423: the file has a password, or the one sent is wrong.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | File id. |

**Send**

| Field | Type | What it is |
|---|---|---|
| `accountId` | string |  |
| `folder` (optional) | string or null | Without it, the folders the file says. |
| `password` (optional) | string |  |

**Get**: [Transfer](#transfer)

**Errors**: 400, 401, 403, 404, 409, 423

### Throw the uploaded file away

`DELETE /api/import/{id}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | File id. |

**Get**: [Ok](#ok)

**Errors**: 401, 403

### Download the settings

`GET /api/settings/export`

**Get**: [SettingsFile](#settingsfile)

**Errors**: 401

### Take the settings from a file

`POST /api/settings/import`

They are added to what is there, without repeating it; the preferences replace it. Mailboxes are recognised by their address.

**Send**: [SettingsFile](#settingsfile)

**Get**: [SettingsImported](#settingsimported)

**Errors**: 400, 401, 403, 413

## Images and tracking pixels

Whose images are shown and who may know when a message is opened.

### Domains whose images are always shown

`GET /api/image-domains`

**Get**: list of [DomainName](#domainname)

**Errors**: 401

### Add a domain

`POST /api/image-domains`

**Send**

| Field | Type | What it is |
|---|---|---|
| `domain` | string |  |

**Get**: list of [DomainName](#domainname)

**Errors**: 400, 401, 403

### Remove a domain

`DELETE /api/image-domains/{dominio}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `dominio` | string | The domain. |

**Get**: list of [DomainName](#domainname)

**Errors**: 401, 403, 404

### Who may use tracking pixels

`GET /api/pixel-allowed`

**Get**: list of string

**Errors**: 401

### Allow them to someone

`POST /api/pixel-allowed`

**Send**

| Field | Type | What it is |
|---|---|---|
| `who` | string | Address or domain. |

**Get**: list of string

**Errors**: 400, 401, 403

### Take the permission away

`DELETE /api/pixel-allowed/{address}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `address` | string | Address or domain. |

**Get**: list of string

**Errors**: 401, 403

## Calendars

CalDAV, read-only iCal addresses and Google.

### My calendars

`GET /api/calendars`

**Get**: list of [CalendarSource](#calendarsource)

**Errors**: 401

### Change name, colour or visibility

`PUT /api/calendars/{id}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Calendar id. |

**Send**

| Field | Type | What it is |
|---|---|---|
| `name` | string |  |
| `color` | string |  |
| `visible` | boolean |  |

**Get**: list of [CalendarSource](#calendarsource)

**Errors**: 400, 401, 403, 404

### Connect a service

`POST /api/calendar-sources`

Google’s are connected through /api/oauth/google/start with `calendar`.

**Send**

| Field | Type | What it is |
|---|---|---|
| `kind` | `caldav`, `ics` |  |
| `name` (optional) | string |  |
| `url` | string |  |
| `user` (optional) | string |  |
| `password` (optional) | string |  |

**Get**: list of [CalendarSource](#calendarsource)

**Errors**: 400, 401, 403, 429, 502

### Disconnect a service

`DELETE /api/calendar-sources/{id}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Service id. |

**Get**: list of [CalendarSource](#calendarsource)

**Errors**: 401, 403, 404

### Read its calendars again

`POST /api/calendar-sources/{id}/refresh`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Service id. |

**Get**: list of [CalendarSource](#calendarsource)

**Errors**: 401, 403, 404, 502

### Events in a period

`GET /api/events`

Repeating ones already arrive one at a time.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `from` | string |  |
| `to` | string |  |
| `tz` | string |  |
| `fast` (optional) | `1` | Those already at hand, at once, with `stale`. |

**Get**: [Events](#events)

**Errors**: 400, 401

### Create an event

`POST /api/events`

**Send**

| Field | Type | What it is |
|---|---|---|
| `calendarId` | string |  |
| `event` | [EventInput](#eventinput) |  |

**Get**: { uid: string }

**Errors**: 400, 401, 403, 404, 502

### Change an event

`PUT /api/events`

**Send**

| Field | Type | What it is |
|---|---|---|
| `target` | [EventTarget](#eventtarget) |  |
| `event` | [EventInput](#eventinput) |  |

**Get**: [Ok](#ok)

**Errors**: 400, 401, 403, 404, 409, 502

### Delete an event

`POST /api/events/delete`

**Send**

| Field | Type | What it is |
|---|---|---|
| `target` | [EventTarget](#eventtarget) |  |
| `single` (optional) | boolean | Only that occurrence, the others stay. |
| `tz` | string |  |

**Get**: [Ok](#ok)

**Errors**: 400, 401, 403, 404, 409, 502

### Search the events

`GET /api/events/search`

From a year ago to a year from now, in title, place, notes and guests. Of a series only the next time.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `q` | string |  |
| `tz` | string |  |

**Get**: [Events](#events)

**Errors**: 400, 401

### Search for a place

`GET /api/places`

OpenStreetMap data. The server asks, not the browser. Below three characters it doesn’t search.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `q` | string |  |

**Get**: { available: boolean; places: list of [Place](#place) }

**Errors**: 400, 401, 429, 502

### Event proposed from a message

`GET /api/message/event`

Day, time and place found in the text. It creates nothing.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `accountId` | string | Mailbox id. |
| `folder` | string | `path` of the folder. |
| `uid` | integer |  |
| `uidValidity` | string |  |
| `tz` | string |  |

**Get**: [EventProposal](#eventproposal)

**Errors**: 400, 401, 404, 409, 502

### Read an invitation

`GET /api/invite`

An .ics attached to a message.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `accountId` | string | Mailbox id. |
| `folder` | string | `path` of the folder. |
| `uid` | integer |  |
| `uidValidity` | string |  |
| `index` (optional) | integer | Attachment number (`index` in the message). |
| `part` (optional) | string | Or its part (`part`), for large messages. |
| `inside` (optional) | string | The way down to an attachment of an attached message. |
| `tz` | string |  |
| `saved` (optional) | `1` | Also look whether it’s already in a calendar. |

**Get**: [Invite](#invite)

**Errors**: 400, 401, 404, 409, 502

### Put an invitation in a calendar

`POST /api/invite`

Without answering whoever invites. If it was cancelled, it’s removed.

**Send**

| Field | Type | What it is |
|---|---|---|
| `message` | { accountId: string; folder: string; uid: integer; uidValidity: string; index?: integer; part?: string; inside?: string; tz: string } |  |
| `calendarId` | string | Empty if it’s already there: it’s updated where it is. |

**Get**: [InviteResult](#inviteresult)

**Errors**: 400, 401, 403, 404, 409, 502

### Answer an invitation

`POST /api/invite/answer`

The answer leaves by mail, through the outbox.

**Send**

| Field | Type | What it is |
|---|---|---|
| `message` | { accountId: string; folder: string; uid: integer; uidValidity: string; index?: integer; part?: string; inside?: string; tz: string } |  |
| `answer` | `accepted`, `declined`, `tentative` |  |
| `calendarId` (optional) | string or null | Where to keep it; without, only the answer leaves. |

**Get**: [InviteResult](#inviteresult)

**Errors**: 400, 401, 403, 404, 409, 502

### Read an .ics file

`POST /api/invite/file`

A file opened from the device, not received by mail: `asks` is always false, because there’s no mailbox to answer from.

**Send**

| Field | Type | What it is |
|---|---|---|
| `content` | string | The text of the file. |
| `tz` (optional) | string |  |
| `saved` (optional) | boolean | Also look whether it’s already in a calendar. |

**Get**: [Invite](#invite)

**Errors**: 400, 401, 403, 502

### Put an .ics file in a calendar

`POST /api/invite/file/keep`

**Send**

| Field | Type | What it is |
|---|---|---|
| `content` | string | The text of the file. |
| `tz` (optional) | string |  |
| `calendarId` | string | Empty if it’s already there: it’s updated where it is. |

**Get**: [InviteResult](#inviteresult)

**Errors**: 400, 401, 403, 404, 409, 502

## Alerts and live updates

Browser notifications, the apps’ channel and the page’s WebSocket.

### The page’s WebSocket

`GET /api/ws`

It only accepts this server’s own page (`Origin`); without a session it closes with code 4401. It sends JSON objects with `type`: `hello`, `mailbox`, `reset`, `changed`, `threads`, `snoozeEnded`, `outbox`, `reads`, `readAll`. The page may send `{"type":"presence","active":true}`: while it’s in front of the user the other browsers get no notifications.

**Errors**: 401

### Alert channel for the apps

`GET /api/notifications`

It stays open (Server-Sent Events): first `pronto` with the server’s time, then an `avviso` event for each notification.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `da` (optional) | integer | Time of the last alert seen, in milliseconds: the missed ones arrive. |
| `battito` (optional) | integer | Seconds between one sign of life and the next. |
| `appuntamenti` (optional) | `1` | Also the reminders of the appointments (`event: true`): whoever asks for them must be able to turn them off. |

**Get**: `text/event-stream`

**Errors**: 400, 401, 403

### Key for browser notifications

`GET /api/push`

**Get**: { publicKey: string }

**Errors**: 401

### Subscribe this browser

`POST /api/push/subscriptions`

**Send**

| Field | Type | What it is |
|---|---|---|
| `endpoint` | string |  |
| `keys` | { p256dh: string; auth: string } |  |

**Get**: [Ok](#ok)

**Errors**: 400, 401, 403

### Remove the subscription

`DELETE /api/push/subscriptions`

**Send**

| Field | Type | What it is |
|---|---|---|
| `endpoint` | string |  |

**Get**: [Ok](#ok)

**Errors**: 400, 401, 403

### Send a test notification

`POST /api/push/test`

**Get**: { delivered: integer }

**Errors**: 401, 403

## Assistants (MCP)

Claude, ChatGPT and other programs that use Posta with a token: a key created by hand, or the permission they ask for by themselves (OAuth).

### The address for assistants

`POST /mcp`

Model Context Protocol over HTTP (JSON-RPC 2.0), with `Authorization: Bearer <token>`. The token decides what can be seen. A message sent from here waits a minute in the outbox.

**Send**

| Field | Type | What it is |
|---|---|---|
| `jsonrpc` | `2.0` |  |
| `id` (optional) | string or integer |  |
| `method` | string |  |
| `params` (optional) | object |  |

**Get**: { jsonrpc: string; id: string or integer; result?: object; error?: { code: integer; message: string } }

**Errors**: 400, 401

### The connected assistants

`GET /api/assistants`

**Get**: { url: string; tokens: list of [Assistant](#assistant) }

**Errors**: 401

### Connect an assistant

`POST /api/assistants`

**Send**

| Field | Type | What it is |
|---|---|---|
| `name` | string |  |
| `scopes` | list of [AssistantScope](#assistantscope) |  |
| `accounts` (optional) | list of string or null | null: every mailbox. |
| `days` (optional) | integer or null | null: no expiry. |
| `password` | string |  |

**Get**: { token: string }

**Errors**: 400, 401, 403, 404, 429

### Disconnect an assistant

`DELETE /api/assistants/{id}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Assistant id. |

**Get**: [Ok](#ok)

**Errors**: 401, 403, 404

### What they did

`GET /api/assistants/activity`

**Get**: list of [AssistantEvent](#assistantevent)

**Errors**: 401

### Ask for help writing, or a summary

`POST /api/writing-help`

No model runs here: the request is read by a connected assistant allowed to prepare drafts (409 if there is none for this mailbox), with the tools `get_writing_request` and `answer_writing_request`. It stays in memory for 30 minutes.

**Send**

| Field | Type | What it is |
|---|---|---|
| `accountId` | string |  |
| `task` | `reply`, `improve`, `summary` | `reply`: a reply. `improve`: the same text, said better. `summary`: the summary of `thread`. |
| `written` (optional) | string | What is already written. |
| `wish` (optional) | string |  |
| `about` (optional) | [MessageRef](#messageref) or null | The message being answered. |
| `thread` (optional) | list of [MessageRef](#messageref) | The conversation to sum up, from the oldest; the latest 25 count. |

**Get**: { id: string; prompt: string; url: string }

**Errors**: 400, 401, 403, 404, 409

### How far it is

`GET /api/writing-help/{id}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Request id. |

**Get**: { id: string; state: `waiting`, `read`, `done`; text: string; by: string }

**Errors**: 401, 404

### Never mind

`DELETE /api/writing-help/{id}`

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Request id. |

**Get**: [Ok](#ok)

**Errors**: 401, 403

## Managing the server

Users, invitations, limits, Google and Microsoft sign-in, version. Only for whoever manages it.

### The server’s users

`GET /api/users`

Owner and managers only.

Who is there and how much they use, never their mail.

**Get**: [ServerUsers](#serverusers)

**Errors**: 401, 403

### Invite someone

`POST /api/users/invites`

Owner and managers only.

Valid for 7 days.

**Send**

| Field | Type | What it is |
|---|---|---|
| `note` (optional) | string |  |

**Get**: [Link](#link)

**Errors**: 400, 401, 403

### Withdraw an invitation

`DELETE /api/users/invites/{id}`

Owner and managers only.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | Invitation id. |

**Get**: [ServerUsers](#serverusers)

**Errors**: 401, 403

### Limits for everyone

`PUT /api/users/limits`

Owner only.

**Send**: [UserLimits](#userlimits)

**Get**: [ServerUsers](#serverusers)

**Errors**: 400, 401, 403

### Limits of one user

`PUT /api/users/{id}/limits`

Owner and managers only.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | User id. |

**Send**: [UserLimits](#userlimits)

**Get**: [ServerUsers](#serverusers)

**Errors**: 400, 401, 403, 404

### Let someone locked out back in

`POST /api/users/{id}/reset`

Owner and managers only.

A link to choose a new password, valid for one day.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | User id. |

**Send**

| Field | Type | What it is |
|---|---|---|
| `password` | string | Your own. |

**Get**: [Link](#link)

**Errors**: 400, 401, 403, 404, 429

### Appoint or remove a manager

`POST /api/users/{id}/role`

Owner only.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | User id. |

**Send**

| Field | Type | What it is |
|---|---|---|
| `manager` | boolean |  |
| `password` | string |  |

**Get**: [ServerUsers](#serverusers)

**Errors**: 400, 401, 403, 404, 429

### Hand the server over

`POST /api/users/{id}/owner`

Owner only.

Only the new owner can give it back.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | User id. |

**Send**

| Field | Type | What it is |
|---|---|---|
| `password` | string |  |

**Get**: [ServerUsers](#serverusers)

**Errors**: 400, 401, 403, 404, 409, 429

### Delete a user

`POST /api/users/{id}/delete`

Owner and managers only.

With everything they have in Posta. It can’t be undone.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `id` | string | User id. |

**Send**

| Field | Type | What it is |
|---|---|---|
| `password` | string |  |

**Get**: [ServerUsers](#serverusers)

**Errors**: 400, 401, 403, 404, 429

### Google and Microsoft sign-in

`GET /api/server/oauth`

Owner and managers only.

**Get**: list of [ServerOauth](#serveroauth)

**Errors**: 401, 403

### Turn one on

`PUT /api/server/oauth/{provider}`

Owner and managers only.

The secret never comes back.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `provider` | `google`, `microsoft` | The service. |

**Send**

| Field | Type | What it is |
|---|---|---|
| `clientId` | string |  |
| `secret` (optional) | string |  |

**Get**: list of [ServerOauth](#serveroauth)

**Errors**: 400, 401, 403, 404

### Turn it off

`DELETE /api/server/oauth/{provider}`

Owner and managers only.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `provider` | `google`, `microsoft` | The service. |

**Get**: list of [ServerOauth](#serveroauth)

**Errors**: 401, 403, 404

### Version, and whether a newer one is out

`GET /api/server/version`

Owner and managers only.

**Get**: [ServerVersion](#serverversion)

**Errors**: 401, 403

### Turn the check on or off

`PUT /api/server/version`

Owner and managers only.

**Send**

| Field | Type | What it is |
|---|---|---|
| `check` | boolean |  |

**Get**: [ServerVersion](#serverversion)

**Errors**: 400, 401, 403

### Check now

`POST /api/server/version/check`

Owner and managers only.

**Get**: [ServerVersion](#serverversion)

**Errors**: 401, 403, 502

## Other

Health, this description and public pages.

### Is the server up?

`GET /healthz`

No sign-in needed.

**Get**: [Ok](#ok)

### This description

`GET /api/openapi.json`

In OpenAPI 3.0 format.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `lang` (optional) | `it`, `en` | Without it, the language of whoever asks; German gets English. |

**Get**: object

**Errors**: 400, 401

### What Posta is

`GET /informazioni`

No sign-in needed.

**Get**: `text/html`

### Privacy

`GET /privacy`

No sign-in needed.

**Get**: `text/html`

### Terms

`GET /condizioni`

No sign-in needed.

**Get**: `text/html`

## Assistants that connect by themselves

ChatGPT, Claude and the others ask for the permission with OAuth 2.1, as the MCP specification wants: they register, send the user to Posta to say yes, and collect a token for `/mcp`.

### Who is asking to connect

`GET /api/assistants/request`

What an assistant writes in the `/oauth/authorize` address it sends the user to (OAuth 2.1 with PKCE). The page shows it before asking for the permission.

**Parameters**

| Field | Type | What it is |
|---|---|---|
| `client_id` | string |  |
| `redirect_uri` | string |  |
| `response_type` | `code` |  |
| `code_challenge` | string |  |
| `code_challenge_method` | `S256` |  |
| `state` (optional) | string |  |
| `scope` (optional) | string |  |
| `resource` (optional) | string |  |

**Get**: [AssistantRequest](#assistantrequest)

**Errors**: 400, 401

### Allow an assistant

`POST /api/assistants/grant`

**Send**

| Field | Type | What it is |
|---|---|---|
| `request` | object | The same fields as /api/assistants/request. |
| `scopes` | list of [AssistantScope](#assistantscope) |  |
| `accounts` (optional) | list of string or null | null: every mailbox. |
| `days` (optional) | integer or null | null: no expiry. |
| `password` | string |  |

**Get**: { redirect: string }

**Errors**: 400, 401, 403, 404, 429

### Where to ask for the permission for /mcp

`GET /.well-known/oauth-protected-resource`

For assistants that connect by themselves (RFC 9728). The same address is in the refusal of /mcp.

No sign-in needed.

**Get**: { resource: string; authorization_servers: list of string; scopes_supported: list of string }

### The same, where those starting from /mcp look for it

`GET /.well-known/oauth-protected-resource/mcp`

No sign-in needed.

**Get**: { resource: string; authorization_servers: list of string; scopes_supported: list of string }

### How to ask for the permission

`GET /.well-known/oauth-authorization-server`

OAuth 2.1 (RFC 8414): only code with PKCE S256, no secrets. The user says yes on `/oauth/authorize`, a page of Posta.

No sign-in needed.

**Get**: { issuer: string; authorization_endpoint: string; token_endpoint: string; registration_endpoint: string; code_challenge_methods_supported: list of string }

### An assistant registers

`POST /oauth/register`

Dynamic registration (RFC 7591), answers 201. Return addresses must be https, or http on localhost. It gives access to nothing: the user’s yes is needed.

No sign-in needed.

**Send**

| Field | Type | What it is |
|---|---|---|
| `client_name` (optional) | string |  |
| `redirect_uris` | list of string |  |

**Get**: { client_id: string; client_name: string; redirect_uris: list of string }

**Errors**: 400, 429

### An assistant collects or renews its token

`POST /oauth/token`

The token lasts an hour; the one that renews it changes at every use, and the previous one is good for two more minutes.

No sign-in needed.

**Send**

| Field | Type | What it is |
|---|---|---|
| `grant_type` | `authorization_code`, `refresh_token` |  |
| `client_id` | string |  |
| `code` (optional) | string |  |
| `code_verifier` (optional) | string |  |
| `redirect_uri` (optional) | string |  |
| `refresh_token` (optional) | string |  |

**Get**: { access_token: string; token_type: string; expires_in: integer; refresh_token: string; scope: string }

**Errors**: 401, 429

## Data shapes

### Error

| Field | Type | What it is |
|---|---|---|
| `error` | string | The message to show, already in the language of whoever asks. |
| `stale` (optional) | boolean | Only with 409: the folder changed on the mail server, the list must be read again. |
| `totpRequired` (optional) | boolean | Only when signing in: the two-step verification code is needed (or was wrong). |

### Ok

| Field | Type | What it is |
|---|---|---|
| `ok` | boolean |  |

### Preferences

| Field | Type | What it is |
|---|---|---|
| `theme` | `system`, `light`, `white`, `sepia`, `dark`, `amoled`, `gray`, `darcula`, `dracula`, `nord` |  |
| `accent` | `blue`, `teal`, `green`, `orange`, `red`, `pink`, `purple`, `graphite` |  |
| `language` | `it`, `en`, `de` or null | null: the device’s language. |
| `pageSize` | integer | Messages per page. |
| `markReadOnOpen` | boolean |  |
| `swipeLeft` | [SwipeAction](#swipeaction) |  |
| `swipeRight` | [SwipeAction](#swipeaction) |  |
| `notificationContent` | `preview`, `full`, `minimal` | What alerts say: the start of the message too, only sender and subject, or nothing. |
| `contactPhotos` | boolean |  |
| `alwaysShowImages` | boolean | External images shown right away, except in spam, trash and with a forged sender. |
| `imagesEverywhere` (optional) | boolean | With `alwaysShowImages`: also in spam and trash, and with a sender that looks forged. Without it, it stays as it was. |
| `spamFilter` | boolean |  |
| `blockTrackers` | boolean | Tracking pixels are never downloaded. |
| `undoSendSeconds` | integer | Seconds to cancel a send (0: it leaves right away). |
| `smartInbox` | boolean |  |
| `trackOpens` | boolean | No longer used by the website, kept for the apps. |
| `askTracking` | boolean |  |
| `mailAlerts` | boolean | New mail alerts, on every device. Those of the calendar are apart. |
| `notifyPeopleOnly` | boolean |  |
| `accountSounds` (optional) | object | The sound of new mail: mailbox id → sound. One that is missing uses the device’s. Without it, it stays as it was. |
| `assistantDirect` (optional) | boolean | What the assistant writes goes straight into the message, without being proposed first. Without it, it stays as it was. |
| `signature` | string | Plain text, for the apps that don’t know `signatureUse`: the server keeps it equal to the signature chosen there. |
| `signatures` | object | Different signatures for single mailboxes: mailbox id → text. |
| `signatureUse` (optional) | [SignatureUse](#signatureuse) or null | Without it, it stays as it was. null: ask /api/signatures, which prepares the signatures. |
| `inviteTarget` | string | Where received appointments go: a calendar id, `app` for another app, empty to ask. |
| `calendarAlerts` (optional) | [CalendarAlerts](#calendaralerts) | Without it, they stay as they were. |

### SignatureUse

Which signature goes where: a signature id, empty for none, null to do as all the mailboxes.

| Field | Type | What it is |
|---|---|---|
| `line` | boolean | The “-- ” line above the signature. |
| `photo` | integer | Largest width of the pictures put in a signature, in pixels; 0: as they are. |
| `boxes` | object | By mailbox; the empty key is for all of them. |

### SignatureInput

| Field | Type | What it is |
|---|---|---|
| `name` | string | Only you see the name. |
| `html` | string | Pictures included (`data:`), 3 MB at most. The server cleans it. |
| `accountId` | string or null | null: for all the mailboxes. |
| `template` (optional) | boolean | A template to start from, not a signature. |
| `design` (optional) | object or null | What it was made with: only the page uses it. |

### Signature

[SignatureInput](#signatureinput) +

| Field | Type | What it is |
|---|---|---|
| `id` | string |  |

### OfficeSignature

A signature for everybody. The server puts it in when the message leaves.

| Field | Type | What it is |
|---|---|---|
| `id` (optional) | string | Chosen by the server. |
| `name` | string |  |
| `on` | boolean |  |
| `html` | string | With the person’s details in double braces: `{{name}}`, `{{role}}`, `{{department}}`, `{{company}}`, `{{phone}}`, `{{mobile}}`, `{{email}}`, `{{website}}`, `{{address}}`, also in Italian and German. 3 MB at most. |
| `design` (optional) | object or null | What it was drawn with. |
| `place` | `instead`, `below` | `instead`: in place of the personal one. `below`: under it. |
| `senders` | list of string | Addresses and domains of the senders. |
| `except` (optional) | list of string |  |
| `towards` | `all`, `inside`, `outside` | `inside`: only to one’s own domain. |
| `kind` | `all`, `fresh`, `reply` | `reply`: replies and forwards. |
| `from` (optional) | string or null |  |
| `until` (optional) | string or null |  |
| `clicks` (optional) | boolean | The links go through this server, which counts how often they are followed. |

### OfficePeople

Everyone’s details, by address: `name`, `role`, `department`, `company`, `phone`, `mobile`, `website`, `address`.

object

### ReadyReplyInput

| Field | Type | What it is |
|---|---|---|
| `name` | string |  |
| `html` | string | With the writer’s details, as in the signatures for everybody, plus `{{recipient}}`, `{{subject}}` and `{{today}}`. At most 1 MB. |
| `senders` (optional) | list of string | Of a shared one: for which addresses and domains. Empty: for everybody. |

### ReadyReply

[ReadyReplyInput](#readyreplyinput) +

| Field | Type | What it is |
|---|---|---|
| `id` | string |  |

### Away

The automatic answer of whoever is away. Once to each person, never to lists and programs.

| Field | Type | What it is |
|---|---|---|
| `on` | boolean |  |
| `from` (optional) | string or null |  |
| `until` (optional) | string or null |  |
| `subject` (optional) | string | Empty: made from that of the message received. |
| `text` | string |  |
| `accounts` (optional) | list of string | The mailboxes it’s for. Empty: all of them. |

### AwayStatus

| Field | Type | What it is |
|---|---|---|
| `own` | [Away](#away) |  |
| `office` | list of { accountId: string; away: [Away](#away) } | Decided by whoever manages the server: they hold if one’s own is off. |
| `active` | list of { accountId: string; office: boolean } | The mailboxes that answer by themselves today. |

### OfficeAway

| Field | Type | What it is |
|---|---|---|
| `email` | string |  |
| `away` | [Away](#away) |  |

### Awaited

| Field | Type | What it is |
|---|---|---|
| `messages` | list of { id: string; accountId: string; messageId: string; until: string; late: boolean; subject: string; to: list of [Address](#address); sentAt: string } |  |

### OfficeClicks

| Field | Type | What it is |
|---|---|---|
| `since` | string |  |
| `days` | integer | How many days count as recent. |
| `signatures` | list of { id: string; name: string; counting: boolean; sent: integer; links: list of { url: string; total: integer; recent: integer }; days: list of { day: string; clicks: integer } } |  |

### SettingsFile

Signatures, rules, categories, ready-made replies, automatic answer and preferences. For whoever manages the server, also what they decided for everybody. No passwords.

object

### SettingsImported

| Field | Type | What it is |
|---|---|---|
| `signatures` | integer |  |
| `rules` | integer |  |
| `topics` | integer |  |
| `senders` | integer |  |
| `replies` | integer |  |
| `away` | boolean |  |
| `office` | integer |  |
| `preferences` | boolean |  |
| `missing` | list of string | Mailboxes of the file that aren’t here. |

### CalendarAlerts

The calendar notifications, separate from those of the mail.

| Field | Type | What it is |
|---|---|---|
| `enabled` | boolean |  |
| `content` | `full`, `minimal` | Title, time and place, or just that there is an appointment. |
| `timed` | list of integer | Usual reminders of a new event with a time. |
| `allDay` | list of integer | Usual reminders of an all-day event, counted from midnight. |
| `forAll` | boolean | The usual ones also apply to events without any. |
| `muted` | list of string | Ids of the calendars that give no notice. |
| `lateMinutes` | integer | How late a notice is still useful, if the server was off. |
| `refreshMinutes` | integer | How often the calendars are read again. |

### SwipeAction

`none`, `delete`, `archive`, `toggleRead`, `toggleFlag`, `snooze`

### ServerRole

Owner (only one), manager or user.

`owner`, `manager`, `user`

### Me

| Field | Type | What it is |
|---|---|---|
| `id` | string |  |
| `name` | string |  |
| `email` | string |  |
| `preferences` | [Preferences](#preferences) |  |
| `hasPassword` | boolean |  |
| `twoFactor` | boolean |  |
| `version` | string | Server version, first two numbers only. |
| `oauth` | list of `google`, `microsoft` | From which sites a mailbox can be connected without a password. |
| `manager` | boolean | True for the owner and the managers. |
| `role` | [ServerRole](#serverrole) |  |
| `accountDefaults` | object | Starting values for a new mailbox. |

### MailServer

| Field | Type | What it is |
|---|---|---|
| `host` | string |  |
| `port` | integer |  |
| `tls` | `tls`, `starttls`, `none` |  |
| `user` | string |  |

### MailServerInput

[MailServer](#mailserver) +

| Field | Type | What it is |
|---|---|---|
| `password` (optional) | string | Empty on a saved mailbox: the previous one stays, but only if the server doesn’t change. |

### Account

| Field | Type | What it is |
|---|---|---|
| `id` | string |  |
| `name` | string |  |
| `displayName` | string | The sender’s name. |
| `email` | string |  |
| `color` | string |  |
| `imap` | [MailServer](#mailserver) |  |
| `smtp` | [MailServer](#mailserver) |  |
| `appendSent` | boolean | Posta puts the copy in Sent, because that service doesn’t do it by itself. |
| `oauth` | `google`, `microsoft` or null | Connected on Google’s or Microsoft’s site, without a password. |

### AccountInput

| Field | Type | What it is |
|---|---|---|
| `name` | string |  |
| `displayName` | string |  |
| `email` | string |  |
| `color` | string |  |
| `imap` | [MailServerInput](#mailserverinput) |  |
| `smtp` | [MailServerInput](#mailserverinput) |  |
| `appendSent` | boolean |  |

### DiscoveredServers

| Field | Type | What it is |
|---|---|---|
| `imap` | [MailServer](#mailserver) |  |
| `smtp` | [MailServer](#mailserver) |  |
| `source` | `domain`, `thunderbird`, `dns`, `guess` | Where the data comes from; `guess` is an attempt. |
| `check` | boolean | The server belongs to another domain and only DNS says so: the reader must check it. |
| `oauthOnly` | boolean | The service no longer accepts passwords from mail programs. |

### Drives

| Field | Type | What it is |
|---|---|---|
| `drives` | list of { id: string; kind: `google`, `microsoft`; email: string } |  |
| `available` | list of `google`, `microsoft` | Services that can be connected here. |

### Folder

| Field | Type | What it is |
|---|---|---|
| `path` | string | The name to use as `folder` in the other calls. |
| `name` | string |  |
| `delimiter` | string |  |
| `parentPath` | string |  |
| `specialUse` | `inbox`, `sent`, `drafts`, `trash`, `archive`, `junk`, `all`, `flagged`, `snoozed` or null |  |
| `selectable` | boolean |  |
| `unread` | integer or null |  |
| `total` | integer or null |  |

### AccountFolders

| Field | Type | What it is |
|---|---|---|
| `accountId` | string |  |
| `folders` | list of [Folder](#folder) |  |
| `error` (optional) | string | The mailbox didn’t answer. |

### Address

| Field | Type | What it is |
|---|---|---|
| `name` | string |  |
| `address` | string |  |
| `photo` (optional) | string | Version of the picture, to pass as `v` to /api/avatar; empty if there is none, missing if not looked for yet. |

### Reads

| Field | Type | What it is |
|---|---|---|
| `opens` | integer |  |
| `first` | string or null |  |
| `last` | string or null |  |
| `auto` | boolean | A program also fetched the image by itself, without anyone reading. |

### MessageRef

Where a message is: all four fields are always needed, taken from a list. If the folder is renumbered the answer is 409.

| Field | Type | What it is |
|---|---|---|
| `accountId` | string |  |
| `folder` | string |  |
| `uid` | integer |  |
| `uidValidity` | string |  |

### MessageSummary

[MessageRef](#messageref) +

| Field | Type | What it is |
|---|---|---|
| `messageId` | string or null |  |
| `inReplyTo` | string or null |  |
| `references` | list of string |  |
| `subject` | string |  |
| `from` | list of [Address](#address) |  |
| `to` | list of [Address](#address) |  |
| `date` | string |  |
| `snippet` | string | Preview, text only. |
| `seen` | boolean |  |
| `flagged` | boolean |  |
| `answered` | boolean |  |
| `draft` | boolean |  |
| `hasAttachments` | boolean |  |
| `size` | integer |  |
| `arrived` | integer | Arrival in the mailbox, in milliseconds: orders the unified lists. |
| `category` | `person`, `notification`, `newsletter` |  |
| `topic` (optional) | string | Id of the category it was put in. |
| `reads` (optional) | [Reads](#reads) |  |
| `spam` (optional) | list of string | Why it looks like spam. |
| `snoozedUntil` (optional) | string |  |

### MessageList

| Field | Type | What it is |
|---|---|---|
| `messages` | list of [MessageSummary](#messagesummary) |  |
| `related` | list of [MessageSummary](#messagesummary) | More messages of the same conversations, such as your replies in Sent. |
| `cursor` | string or null | To pass back for the next page; null: that was the last. |
| `errors` | list of { accountId: string; error: string } | Mailboxes that didn’t answer. |
| `reset` | boolean | The folder changed: start again from the first page. |
| `stale` (optional) | boolean | Answer kept from before (`quick=1`): ask again for the real one. |
| `pending` (optional) | list of string | Late mailboxes (`fast=1`): their messages come with the next page. |

### Attachment

| Field | Type | What it is |
|---|---|---|
| `index` | integer |  |
| `part` (optional) | string | If present, the attachment is asked for with `part` instead of `index`. |
| `filename` | string |  |
| `mimeType` | string |  |
| `size` | integer |  |
| `inline` | boolean |  |
| `contentId` | string or null |  |
| `invoice` (optional) | boolean | It can be read as an electronic invoice. |

### DomainName

| Field | Type | What it is |
|---|---|---|
| `domain` | string |  |
| `display` | string |  |

### Unsubscribe

`clic`: the server does it through /api/message/unsubscribe; `mail`: a message to send; `pagina`: a site to open, also taken from the text.

| Field | Type | What it is |
|---|---|---|
| `kind` | `clic`, `mail`, `pagina` |  |
| `host` (optional) | string |  |
| `mailto` (optional) | string |  |
| `url` (optional) | string |  |

### MessageDetail

[MessageRef](#messageref) +

| Field | Type | What it is |
|---|---|---|
| `messageId` | string or null |  |
| `inReplyTo` | string or null |  |
| `references` | list of string |  |
| `subject` | string |  |
| `from` | list of [Address](#address) |  |
| `to` | list of [Address](#address) |  |
| `cc` | list of [Address](#address) |  |
| `bcc` | list of [Address](#address) |  |
| `replyTo` | list of [Address](#address) |  |
| `date` | string |  |
| `seen` | boolean |  |
| `flagged` | boolean |  |
| `text` | string or null |  |
| `html` | string or null | Already sanitized, but still to be shown in an isolated frame, without scripts. |
| `css` | string |  |
| `htmlStyle` | `simple`, `designed` or null |  |
| `remoteContentBlocked` | integer | How many external images were held back. |
| `remoteContentLoaded` | boolean |  |
| `senderDomain` | [DomainName](#domainname) or null |  |
| `imagesAllowedBy` | [DomainName](#domainname) or null |  |
| `allowlistSkipped` | `dmarc-fail` or null |  |
| `trackers` (optional) | { count: integer; names: list of string; blocked: boolean; passed: list of string; allowedBy: string or null } | Tracking pixels found. |
| `attachments` | list of [Attachment](#attachment) |  |
| `partial` (optional) | boolean | Large message: only headers and text were downloaded. |
| `pec` (optional) | { kind: `message`, `anomaly`, `receipt`; receipt?: `accettazione`, `non-accettazione`, `presa-in-carico`, `avvenuta-consegna`, `errore-consegna`, `preavviso-errore-consegna`, `rilevazione-virus` } | Italian certified mail: what the envelope says it is. The real message is the `postacert.eml` attachment. The provider’s signature isn’t verified. |
| `unsubscribe` (optional) | [Unsubscribe](#unsubscribe) |  |
| `unsubscribeForged` (optional) | boolean | The sender check failed: warn before unsubscribing. |
| `unsubscribedAt` (optional) | string | When you already unsubscribed. |
| `category` (optional) | `person`, `notification`, `newsletter` |  |
| `code` (optional) | string | One-time code found in the message. |
| `reads` (optional) | [Reads](#reads) |  |
| `spam` (optional) | list of string |  |
| `snoozedUntil` (optional) | string |  |

### AttachedMessage

| Field | Type | What it is |
|---|---|---|
| `subject` | string |  |
| `from` | list of [Address](#address) |  |
| `to` | list of [Address](#address) |  |
| `cc` | list of [Address](#address) |  |
| `date` | string or null |  |
| `text` | string or null |  |
| `html` | string or null |  |
| `css` | string |  |
| `htmlStyle` | `simple`, `designed` or null |  |
| `remoteContentBlocked` | integer |  |
| `remoteContentLoaded` | boolean |  |
| `attachments` | list of [Attachment](#attachment) |  |

### Invoices

| Field | Type | What it is |
|---|---|---|
| `invoices` | list of { title: string; date: string; total: string; format: string; signed: boolean; sections: list of { title: string; rows: list of { label: string; value: string; note?: string }; lines?: boolean } } |  |
| `warning` | string |  |

### MessageCheck

| Field | Type | What it is |
|---|---|---|
| `verdict` | `ok`, `warning`, `danger` |  |
| `notes` | list of { level: `ok`, `info`, `warning`, `danger`; text: string } | The reasons, most serious first. |
| `blocked` (optional) | list of string | Attachments with a virus: to open only after a confirmation. |
| `reported` (optional) | boolean | Whether the warnings were reported as wrong. Missing if there is nothing to report. |

### MessageAction

What to do: `type` and, for some actions, one more field.

- { type: `seen`; value: boolean }
- { type: `flagged`; value: boolean }
- { type: `move`; destination: string }
- { type: `archive`, `delete`, `unsnooze` }
- { type: `snooze`; until: string }

### UndoInfo

Where the messages ended up: to undo, move them from `folder` to `restoreTo`.

| Field | Type | What it is |
|---|---|---|
| `accountId` | string |  |
| `folder` | string |  |
| `uidValidity` | string |  |
| `uids` | list of integer |  |
| `restoreTo` | string |  |

### ActionResult

| Field | Type | What it is |
|---|---|---|
| `undo` | list of [UndoInfo](#undoinfo) |  |
| `permanent` | boolean | Deleted for good: it can’t be undone. |
| `createdFolders` | list of string |  |

### ReadAllResult

| Field | Type | What it is |
|---|---|---|
| `marked` | list of { accountId: string; folder: string; uidValidity: string; uids: list of integer } |  |
| `errors` | list of { accountId: string; error: string } |  |
| `pending` (optional) | boolean | It takes long: it goes on by itself, then the `readAll` event arrives. |

### ComposePayload

| Field | Type | What it is |
|---|---|---|
| `accountId` | string |  |
| `to` | string | Addresses separated by commas. |
| `cc` | string |  |
| `bcc` | string |  |
| `subject` | string |  |
| `html` | string |  |
| `inReplyTo` (optional) | string or null |  |
| `references` (optional) | list of string |  |
| `forwardFrom` (optional) | [MessageRef](#messageref) + { indices?: list of integer; parts?: list of string } or null | Attachments to carry over from an existing message. |
| `replaceDraft` (optional) | [MessageRef](#messageref) or null | The draft to replace. |
| `answering` (optional) | [MessageRef](#messageref) or null | The message being answered. |
| `sendAt` (optional) | string or null | Scheduled send, at most five years ahead. |
| `undoSeconds` (optional) | integer | Seconds during which it can still be cancelled. |
| `autosave` (optional) | string | Id of the autosave, deleted at this point. |
| `awaitUntil` (optional) | string or null | If nobody has answered by then, gives notice. After it leaves. |
| `track` (optional) | boolean | Adds the reading pixel. |
| `trackNotice` (optional) | boolean | With `track`: a line at the bottom tells the recipient. |

### SendResult

| Field | Type | What it is |
|---|---|---|
| `messageId` | string |  |
| `savedToSent` | boolean |  |
| `warning` | string or null |  |
| `queued` (optional) | { id: string; sendAt: string; scheduled: boolean } | It waits in the outbox: to be cancellable or because it is scheduled. |

### DraftResult

| Field | Type | What it is |
|---|---|---|
| `draft` | [MessageRef](#messageref) or null |  |

### Autosave

| Field | Type | What it is |
|---|---|---|
| `accountId` | string |  |
| `to` | string |  |
| `cc` | string |  |
| `bcc` | string |  |
| `subject` | string |  |
| `html` | string |  |
| `inReplyTo` | string or null |  |
| `references` | list of string |  |
| `forwardFrom` | [MessageRef](#messageref) or null |  |
| `forwardAttachments` | list of [Attachment](#attachment) |  |
| `replaceDraft` | [MessageRef](#messageref) or null |  |
| `answering` | [MessageRef](#messageref) or null |  |
| `files` | list of string | Only the names of the attached files. |
| `track` (optional) | boolean |  |

### OutboxItem

| Field | Type | What it is |
|---|---|---|
| `id` | string |  |
| `accountId` | string |  |
| `sendAt` | string |  |
| `scheduled` | boolean |  |
| `state` | `waiting`, `sending`, `failed`, `saving`, `sent` | `saving` and `sent`: it already left, the copy in Sent is missing. |
| `attempts` | integer |  |
| `error` | string or null |  |
| `subject` | string |  |
| `to` | list of [Address](#address) |  |
| `assistant` | string or null | The assistant that wrote it. |

### TrackedMessage

| Field | Type | What it is |
|---|---|---|
| `accountId` | string |  |
| `messageId` | string |  |
| `subject` | string or null |  |
| `to` | list of [Address](#address) |  |
| `sentAt` | string |  |
| `reads` | [Reads](#reads) |  |

### RuleInput

| Field | Type | What it is |
|---|---|---|
| `all` | boolean | True: every condition must hold. False: one is enough. |
| `conditions` | list of { in: `any`, `subject`, `text`, `from`; words: string } |  |

### Rule

[RuleInput](#ruleinput) +

| Field | Type | What it is |
|---|---|---|
| `id` | string |  |

### TopicInput

| Field | Type | What it is |
|---|---|---|
| `name` | string |  |
| `rules` (optional) | list of [RuleInput](#ruleinput) |  |

### Topics

| Field | Type | What it is |
|---|---|---|
| `on` | boolean |  |
| `available` | boolean |  |
| `topics` | list of { id: string; name: string; builtin: boolean; hidden?: boolean; rules: list of [Rule](#rule); total: integer; unread: integer } |  |
| `suggestions` | list of { name: string; words: string; count: integer } | Frequent senders in no category. |
| `removed` | integer | How many built-in ones were deleted. |
| `preparing` (optional) | boolean |  |

### SpamLearned

| Field | Type | What it is |
|---|---|---|
| `spam` | integer |  |
| `ham` | integer | Examples of good mail. |

### Subscriptions

| Field | Type | What it is |
|---|---|---|
| `senders` | list of { accountId: string; address: string; name: string; count: integer; last: string; message: [MessageRef](#messageref) or null; unsubscribe: [Unsubscribe](#unsubscribe) or null; unsubscribedAt: string or null } |  |
| `mailboxes` | list of { accountId: string; scanned: integer; total: integer; scanning: boolean; complete: boolean; limited: boolean; error: string or null } |  |

### CalendarSource

| Field | Type | What it is |
|---|---|---|
| `id` | string |  |
| `kind` | `caldav`, `ics`, `google` |  |
| `name` | string |  |
| `host` | string or null |  |
| `user` | string |  |
| `calendars` | list of { id: string; name: string; color: string; visible: boolean; writable: boolean } |  |

### EventInput

| Field | Type | What it is |
|---|---|---|
| `title` | string |  |
| `start` | string | ISO date and time, or just the date if it lasts all day. |
| `end` | string |  |
| `allDay` (optional) | boolean |  |
| `tz` | string |  |
| `location` (optional) | string |  |
| `description` (optional) | string |  |
| `repeat` (optional) | `daily`, `weekly`, `monthly`, `yearly` or null |  |
| `repeatUntil` (optional) | string or null |  |
| `changeRepeat` (optional) | boolean | On an existing event: the repetition written here applies. |
| `reminders` (optional) | list of integer | Minutes before the start. Without it, the ones it has stay. |
| `guests` (optional) | list of string | Addresses to invite: they get a mail. Without it, the ones it has stay. |
| `from` (optional) | string | Mailbox the invitations leave from. |

### Guest

| Field | Type | What it is |
|---|---|---|
| `address` | string |  |
| `name` | string |  |
| `state` | `accepted`, `declined`, `tentative`, `waiting` |  |

### Place

| Field | Type | What it is |
|---|---|---|
| `title` | string |  |
| `detail` | string |  |
| `address` | string | All on one line, to write in the event. |

### EventProposal

| Field | Type | What it is |
|---|---|---|
| `title` | string |  |
| `start` | string | Empty if the text has no day. |
| `end` | string |  |
| `allDay` | boolean |  |
| `location` | string |  |
| `description` | string |  |

### Invite

| Field | Type | What it is |
|---|---|---|
| `checked` | boolean | Every calendar said whether it already has it. |
| `events` | list of { uid: string; title: string; start: string; end: string; allDay: boolean; location: string; description: string; recurring: boolean; organizer: string or null; guests: list of [Guest](#guest); join: string or null; cancelled: boolean; asks: boolean; reply: [Guest](#guest) or null; answer: `accepted`, `declined`, `tentative`, ``; saved: { calendarId: string; calendar: string; start: string; end: string; allDay: boolean; same: boolean } or null } |  |

### InviteResult

| Field | Type | What it is |
|---|---|---|
| `added` | integer |  |
| `updated` | integer |  |
| `removed` | integer |  |

### EventTarget

Which event: the values come from GET /api/events.

| Field | Type | What it is |
|---|---|---|
| `calendarId` | string |  |
| `href` | string |  |
| `etag` (optional) | string or null |  |
| `recurrenceId` (optional) | string or null |  |
| `occurrence` (optional) | string | Start of the occurrence touched. |

### Events

| Field | Type | What it is |
|---|---|---|
| `events` | list of { calendarId: string; href: string; etag: string or null; editable: boolean; uid: string; title: string; start: string; end: string; allDay: boolean; location: string; description: string; tentative: boolean; recurring: boolean; repeat: `daily`, `weekly`, `monthly`, `yearly`, `custom` or null; repeatUntil: string or null; recurrenceId: string or null; organizer: string or null; attendees: list of string; guests: list of [Guest](#guest); reminders: list of integer; join: string or null } |  |
| `errors` | list of { calendarId: string; name: string; error: string } |  |
| `stale` (optional) | boolean |  |

### Session

| Field | Type | What it is |
|---|---|---|
| `id` | string |  |
| `current` | boolean | It’s the one asking. |
| `createdAt` | string |  |
| `lastUsed` | string |  |
| `userAgent` | string |  |
| `ip` | string |  |

### SecurityEvent

| Field | Type | What it is |
|---|---|---|
| `id` | integer |  |
| `at` | string |  |
| `kind` | string |  |
| `failed` | boolean |  |
| `ip` | string |  |
| `userAgent` | string |  |
| `detail` | string |  |

### Passkeys

| Field | Type | What it is |
|---|---|---|
| `available` | boolean | They need a domain name: with an IP address it’s false. |
| `passkeys` | list of { id: string; name: string; createdAt: string; lastUsed: string or null } |  |

### AssistantScope

`mail:read`, `mail:organize`, `mail:draft`, `mail:send`, `calendar:read`, `calendar:write`

### Assistant

| Field | Type | What it is |
|---|---|---|
| `id` | string |  |
| `name` | string |  |
| `scopes` | list of [AssistantScope](#assistantscope) |  |
| `accounts` | list of string or null | null: every mailbox. |
| `createdAt` | string |  |
| `expiresAt` | string or null |  |
| `lastUsed` | string or null |  |
| `lastIp` | string or null |  |
| `site` | string or null | The site it connected from by itself; null if it uses a key. |

### AssistantRequest

| Field | Type | What it is |
|---|---|---|
| `name` | string |  |
| `site` | string | The site that receives the permission. |
| `known` | boolean | False if it isn’t one of the well-known assistants. |
| `scopes` | list of [AssistantScope](#assistantscope) |  |
| `refuse` | string | Where to go to tell it no. |

### AssistantEvent

| Field | Type | What it is |
|---|---|---|
| `id` | integer |  |
| `at` | string |  |
| `assistant` | string |  |
| `tool` | string |  |
| `mailbox` | string |  |
| `detail` | string |  |
| `failed` | boolean |  |
| `times` | integer |  |

### UserLimits

0: no limit. null: like everyone else.

| Field | Type | What it is |
|---|---|---|
| `accounts` (optional) | integer or null |  |
| `sends` (optional) | integer or null | Messages a day. |
| `cache` (optional) | integer or null | MB of mail kept ready. |

### ServerUsers

| Field | Type | What it is |
|---|---|---|
| `users` | list of { id: string; name: string; createdAt: string; lastSeen: string or null; twoFactor: boolean; role: [ServerRole](#serverrole); me: boolean; accounts: integer; sends: integer; cache: integer; limits: [UserLimits](#userlimits); ownLimits: [UserLimits](#userlimits) } |  |
| `invites` | list of { id: string; note: string; createdAt: string; expiresAt: string } |  |
| `limits` | [UserLimits](#userlimits) |  |

### Link

| Field | Type | What it is |
|---|---|---|
| `url` | string | Only seen now: it works once. |
| `expiresAt` | string |  |

### ServerOauth

| Field | Type | What it is |
|---|---|---|
| `provider` | `google`, `microsoft` |  |
| `clientId` | string or null |  |
| `fixed` | boolean | Comes from the server’s configuration: it can’t be changed from here. |
| `redirect` | string | The return address to register with Google or Microsoft. |

### ServerVersion

| Field | Type | What it is |
|---|---|---|
| `version` | string |  |
| `check` | boolean | It asks GitHub once a day. |
| `checkedAt` | string or null |  |
| `newer` | string or null |  |
| `notes` | string |  |

### Transfer

| Field | Type | What it is |
|---|---|---|
| `id` | string |  |
| `kind` | `export`, `import` |  |
| `accountId` | string |  |
| `name` | string | File name. |
| `state` | `running`, `done`, `failed`, `cancelled` |  |
| `error` | string or null |  |
| `done` | integer | Messages done. |
| `skipped` | integer | Already there. |
| `failed` | integer |  |
| `folder` | string | The folder it is at. |
| `percent` | integer |  |

---

This page is generated: change `server/api-docs`, then run `node server/api-docs/build.mjs`.
