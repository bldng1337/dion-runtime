---
name: create-extension
description: Create and scaffold Dion runtime extensions — TypeScript/JavaScript modules that provide browseable/searchable media/sources, trackers, and other functionality for the Dion runtime. Use this when the user asks to create, scaffold, build, test, or structure a Dion extension, or to understand the Dion extension API.
---
# Creating Dion Extensions

A Dion **extension** is a bundled JavaScript module that plugs into the Dion runtime
(a Rust host embedding the `boa_engine` JS VM). Extensions provide media content
"entries" (books, comics, videos, audio) and the "sources" to play/read them from a website or API or give the ability to transform entries.

This skill tells you how to scaffold, implement, build, test, and package an extension.

## Mental model: how an extension runs
1. Source lives in `src/main.ts` as an ES module with a **`default export` class**.
2. `dion-bundle` (via `bun run build`) compiles `src/main.ts` into a single
   `.dist/<name>.dion.js` file. The first line is a `//<metadata-json>` comment; the rest is the bundled code. The built-in modules (`network`, `parse`, `setting`, `auth`, `permission`, `convert`, `library`, ...) are kept **external** (provided by the host at runtime), so the bundle is small.
3. At runtime the host:
   - reads the metadata comment, checks `api_version` compatibility,
   - parses the module, instantiates the default-exported class,
   - calls `load()` once if present,
   - then calls interface methods (`browse`, `search`, `detail`, `source`, …) as needed, each of which **must return a Promise**.

Everything crosses the JS↔Rust boundary as JSON, so return plain JSON-serialisable objects.

## Scaffolding
The `@dion-js/extension-scripts` package ships a `dion-create` CLI. Run interactively or non-interactively:

```sh
bunx dion-create                      # interactive prompts
bunx dion-create ./extensions/my-ext  # create at a path
bunx dion-create -y --name my-ext --media Book --url https://example.com
```

Flags: `--name/-n`, `--description`, `--url`, `--author`, `--icon`, `--keywords`
(comma-separated), `--media` (comma-separated: `Video,Comic,Audio,Book,Unknown`), `-y/--yes` (non-interactive with defaults). It generates `package.json`, `tsconfig.json`, `biome.json`, `src/main.ts`, and `src/main.test.ts`. Follow the printed next steps: `bun install`.

## `package.json` — the extension manifest

`package.json` doubles as the **Dion metadata manifest**. At bundle time `dion-bundle` reads it, validates the Dion fields, and writes them into the `//<metadata>` header. The canonical Dion field names come from the `ExtensionMetadata` schema — **note these differ from the npm-standard names** (`desc` not `description`, `authors` not `author`, `tags` not `keywords`). The npm-standard fields are harmless but **ignored** for Dion metadata.

Required Dion fields (validation fails without these):
| Field | Type | Notes |
|---|---|---|
| `id` | string | Stable unique id. `dion-create` generates a UUID. |
| `name` | string | Display name. |
| `url` | string | The source website the extension talks to. |
| `icon` | string | Icon URL. |
| `version` | string | Semver-ish version, e.g. `1.0.0`. |
| `license` | string | SPDX string, e.g. `MIT`, `ISC`. |
| `api_version` | string | **Semver requirement** matched against the host runtime version. Use `"*"` unless you need to pin a host range (e.g. `">=1.0.0"`). A mismatch marks the extension `compatible: false`. |
| `nsfw` | boolean | Mark adult content. |
| `media_type` | `MediaType[]` | Any of: `Video`, `Comic`, `Audio`, `Book`, `Unknown`. |
| `extension_type` | `ExtensionType[]` | Declared capabilities. **Hand-authored** — `dion-bundle` does not derive it from your code, it copies whatever you write here into the metadata. The app uses it to filter/show extensions; an empty array (`[]`, the scaffold default) is treated as "provides everything". Variants and how they map to interfaces are listed below. Full schema in `@dion-js/runtime-types/runtime`. |

Optional Dion fields: `desc` (string), `authors` (string[]), `tags` (string[]),
`lang` (string[]), `repo` (string — usually auto-filled from git), `settings`, `accounts`,
`permissions` (`Permission[]`).

`permissions` declares what the extension needs up front, e.g. the hosts it will fetch from:

```json
"permissions": [
  { "type": "Network", "domains": ["example.com", "cdn.example.com", "api.example.com"] }
]
```

Hosts grant declared permissions at install time. A fetch to an undeclared host
prompts the user once per host; a denied host fails the fetch with a JS error
until granted. List every host you fetch from, including image/CDN hosts.
Other permission types (`Storage`, `ArbitraryNetwork`, `ActionPopup`, `Library`,
`LibraryImport`) are prompted for when first used; declaring them shows them to
the user at install time.

Also required by the tooling: `"type": "module"`, `"private": true`, and the standard `scripts` block:

```json
"scripts": {
  "test": "bun test",
  "lint": "bunx biome check",
  "format": "bunx biome format --write",
  "build": "bunx dion-bundle",
  "check-types": "bunx tsc --noEmit"
}
```

Typical dependencies (use `catalog:` inside the Dion workspace, concrete versions outside):

- `@dion-js/runtime-lib` — the `DionExtension` base class + helpers (settings, auth, ui).
- `@dion-js/runtime-types` — runtime + extension type definitions (data shapes, interfaces).
- `@dion-js/extension-types` — ambient declarations for the built-in modules.
- `valibot`, `@biomejs/biome`, `typescript`, `@types/bun`.
- dev: `@dion-js/runtime` (native test runtime), `@dion-js/extension-test-utils` (test helpers).

## The extension class & interfaces

An extension is a class that `implements` one or more interfaces from
`@dion-js/runtime-types/extension`. Subclass `DionExtension` from `@dion-js/runtime-lib` to
get settings/auth registration and lifecycle wiring for free.

```ts
import { DionExtension } from "@dion-js/runtime-lib";
import { SourceProvider } from "@dion-js/runtime-types/extension";
import type {
  EntryDetailedResult, EntryId, EntryList, EpisodeId,
  EventData, EventResult, Setting, SourceResult,
} from "@dion-js/runtime-types/runtime";

export default class extends DionExtension implements SourceProvider {
  settings = {};          // declare ExtensionSetting<T> entries here
  accounts = {};          // declare AuthAccount entries here

  async onEvent(_data: EventData): Promise<EventResult | undefined> { return undefined; }

  async browse(page: number, settings: Record<string, Setting>): Promise<EntryListResult> { /* … */ }
  async search(page: number, filter: string, settings: Record<string, Setting>): Promise<EntryListResult> { /* … */ }
  async detail(entryid: EntryId, settings: Record<string, Setting>): Promise<EntryDetailedResult> { /* … */ }
  async source(epid: EpisodeId, settings: Record<string, Setting>): Promise<SourceResult> { /* … */ }
  async handleUrl?(url: string): Promise<boolean> { return false; }
}
```

### Interfaces (what you can implement)

| Interface | Methods | Purpose |
|---|---|---|
| `Extension` (base, always) | `onEvent`, `validate`, optional `handleProxy` | Lifecycle, auth validation, HTTP proxy interception. |
| `SourceProvider` | `browse`, `search`, `detail`, `source`, optional `refresh`, optional `handleUrl` | The common case: provide entries + sources from a site. |
| `EntryExtension` | optional `mapEntry`, `onEntryActivity` | Post-process/transform entries another provider returned. |
| `SourceProcessorExtension` | `mapSource` | Transform/rewrite a source another provider returned. Receives the entry the episode belongs to (with every entry extension applied) as 4th argument. |

Method-name spellings matter exactly — the host dispatches by name
(`browse`, `search`, `detail`, `refresh`, `source`, `mapEntry`, `onEntryActivity`, `mapSource`,
`handleUrl`, `handleProxy`, `onEvent`, `validate`, `load`). Use the TypeScript interfaces to get the correct signatures.

#### `mapEntry` conventions

- **`meta` keys are namespaced per extension.** All entry processors share the
  entry's one `meta` map. Only write keys prefixed with your own extension id or some other unique namespace (`"<your-extension-id>:<key>"`, e.g. `my-tracker:mediaId`); reading any key (including other extensions') is fine.
- **`ui` is per-owner.** The host hands `mapEntry` an entry whose `ui` is
  cleared; whatever `ui` you return is rendered as *your* extension's section,
  stacked after the source extension's UI. You cannot read or splice into the
  source UI from `mapEntry`. Return the entry with `ui` unset if you don't
  want a UI section.
- **External ids go under `id:<service>`.** A tracker that knows the entry's id
  on a service publishes it as `meta["id:anilist"] = "21"` (`id:mal`,
  `id:kitsu`, ...), so other extensions (skip-time providers, other trackers)
  can look it up without depending on that tracker. Keep your own binding in
  your entry settings too: `meta` is rebuilt from your `mapEntry` and is
  missing while you are disabled or right after the user migrated the entry.

#### Trackers: two-way sync and importing

A tracker is an `EntryProcessor` attached to the user's entries. With the
`library` module it can also pull changes from its service:

- `getEntries()` lists the entries it is bound or attached to, with the user's
  `rating` (0–1), `note`, `status` (`Current`/`Completed`/`Planning`/`Paused`/
  `Dropped`) and `progress`, plus its own entry settings. Use those settings
  (your binding) to find which entries you already track.
- `setRating`/`setStatus` write back. Pass the service's change time as
  `changedAt`: the host keeps whichever value changed last and resolves
  `false` when it kept its own. Changes the user makes reach you as
  `RatingActivity`/`NoteActivity`/`StatusActivity` in `onEntryActivity`,
  except for changes you made yourself. Notes are one way: the host never
  takes a note from an extension.
- `importEntries([...])` adds entries from the user's list on the service that
  are not in the library yet. They get you as source *and* as entry
  extension: put the binding into `entry_settings` (it travels with the entry
  when the user migrates it to a real source), `status` picks the category.
  Importing the same entry again leaves it alone (`Exists`). To serve those
  entries, declare `{ "type": "EntryProvider", "has_search": ..., "has_sources":
  false }` and implement `detail` (return as many episodes as you know or the
  user has read; they are shown but cannot be opened) — the host refreshes
  them like any other entry. `removeEntry` removes one of your own entries;
  offer it as an opt-in setting, since users may keep entries they dropped on
  the service.

### Declaring `extension_type`
`extension_type` is a tagged union discriminated by `type`. Declare the variants matching the interfaces you implement (you can list more than one). The host does **not** infer these from your methods, so an unlisted capability won't be exposed.

| Variant | Fields | Declare when you implement |
|---|---|---|
| `EntryProvider` | `has_search: boolean`, optional `has_sources: boolean` (default `true`) | `SourceProvider` (set `has_search` to whether search is meaningfully supported; `has_sources: false` for providers that only describe entries, like trackers: their episodes are display-only and they are no migration target). |
| `SourceProcessor` | `sourcetypes: SourceType[]`, `opentype: SourceOpenType[]` (`"Download"`/`"Stream"`); opentype handles if the extension gets called for streamed in sources or only applies to downloading jobs, use download for longer running jobs and stream for quicker things that the user wants to have in general | `SourceProcessorExtension` (`mapSource`). |
| `EntryProcessor` | `trigger_map_entry: boolean`, `trigger_on_entry_activity: boolean`; these two denote if this extension 1. wants to rewrite EntryDetailed data of the Entries its attached to and for trigger_on_entry_activity if it wants to be notified if the user has read/watched/listened to an episode of this Entry (useful for tracking type extensions) | `EntryExtension` (`mapEntry` / `onEntryActivity`). |
| `URLHandler` | `url_patterns: string[]`; url_patterns denotes on what url patterns the extension gets invoked | `handleUrl`. |

Example: a `SourceProvider` with search and url-opening capabilities:
```json
"extension_type": [
  { "type": "EntryProvider", "has_search": true },
  { "type": "URLHandler", "url_patterns": ["https://example.com/entry/*"] }
]
```

### Lifecycle

- `load()` — called once after construction, before any other method. Use it to register
  settings/auth. `DionExtension.load()` already registers everything declared in
  `this.settings`/`this.accounts`, binds methods, then calls `onload()`.
- `onload()` — override this (not `load()`) when subclassing `DionExtension` for your own
  one-time setup.
- All data methods are async and may be cancelled; do not block on sync work.
- Calls run concurrently on one JS thread, like requests on a server: a `mapEntry` can
  start while an `onEvent` (say, a sync) is still awaiting the network or the
  `library` module, and the host may call back into the extension while one of its
  host calls is pending (an `importEntries` maps the new entries through the importing
  extension). Guard shared state across `await`s, e.g. share one in-flight promise
  instead of starting a second token refresh. Only synchronous work (a long loop)
  holds up the extension's other calls.

## Built-in modules (provided by the host)

These are **external** — import them, do not bundle them. Ambient types come from
`@dion-js/extension-types`; look there for full signatures and data types.

- `network` — `fetch(url, options?)`, `getCookies()`, `getProxyAddress()`. `fetch` returns a
  `DionResponse` with `status`, `headers`, `body` (string), `bytes` (`Uint8Array` — use this to
  download books/covers as raw data), `json`, `ok`. Request bodies may be a string or a
  `Uint8Array`. Cookies are managed automatically by the host's cookie jar.
- `cache` — persistent, per-extension caches living below the extension data dir (they survive
  restarts). `openKvCache(name, { defaultTtl? })` for KV caches with optional TTL (seconds;
  per-`set` override: `set(key, value, ttlSeconds)`), `openLruCache(name, { maxEntries?, maxBytes?,
  defaultTtl? })` for LRU caches that evict the least recently used entry when a limit is exceeded.
  Both return a `Cache` with `get/peek/set/has/delete/keys/size/clear` (all async except opening).
  Values may be any JSON value or a `Uint8Array` (stored/restored as raw bytes); expired or evicted
  entries read back as `undefined`.
- `filesystem` — permission-gated file access. `getDataDir()` returns the extension's private
  directory (no permission needed below it — also where you should put large scratch data);
  `readTextFile`/`readFile`/`writeTextFile`/`writeFile`/`deleteFile`/`exists`/`stat`/`createDir`/
  `removeDir`/`readDir`/`joinPaths`. Anything outside the data dir requires a
  `{ type: "Storage", path, write }` permission: the runtime prompts the user once per directory
  (write ops need `write: true`). Ask up front via `permission.requestPermission` for a user-picked
  directory (see the `DirectoryPicker` setting UI) so later file ops never prompt.
- `parse` — `parseHtml(input)`, `parseHtmlFragment(input)`. Returns a `DionElement` tree
  with jQuery-like `select(new CSSSelector("div.foo"))`, `attr`, `children`, `text`,
  `paragraphs`. `DionElementArray` supports `map/filter/get/first/length`.
- `metadata` — inspect book/audio containers you already hold as bytes (from
  `filesystem.readFile` or `fetch(...).bytes`): `inspect(data, hint?)` parses a one-shot
  metadata snapshot; `openArchive(data, hint?)` returns a reusable `Archive` whose
  `read(path)`/`readText(path)`/`entries()` pull content (pages, covers, chapters) out of the
  container without re-parsing it. Supported: EPUB (title, creators, TOC, spine, cover,
  manifest resources), ZIP/CBZ, MP4/M4A/M4B (tags, chapters, artwork) and MP3/FLAC/OGG/WAV
  audio (tags, artwork). `hint` is a filename/extension used for ambiguous content (e.g. an
  EPUB missing its mimetype entry). EPUB resource paths are root-absolute (`/OEBPS/...`) —
  pass the exact strings from `resources`/`coverPath`/`spine` back into `archive.read`.
- `setting` — `getSetting(id, kind)`, `registerSetting(id, setting, kind)`,
  `setEntrySetting(entry, key, value)`. `kind` is `"Extension"` (browse settings are not stored by
  the runtime: they are passed to `browse`/`search`). Prefer the typed
  helpers in `@dion-js/runtime-lib` (`ExtensionSetting`, `SettingStore`). A setting with the
  `Directory` UI (`new DirectoryPicker(write?)` from `runtime-lib/settings`) is rendered by the
  host as a system directory picker; its string value is the picked directory's filesystem path —
  use it with the `filesystem` module (grant Storage permission once, then read/write below it).
- `auth` — `mergeAuth(account)`, `isLoggedIn(domain)`, `invalidate(domain)`,
  `getAuthSecret(domain)`. Prefer `AuthAccount` from `runtime-lib`.
- `permission` — `requestPermission(permission, msg?)`, `hasPermission(permission)`.
  `Permission` is a tagged union: `{ type:"Network", domains }`, `{ type:"Storage", path, write }`,
  `{ type:"ArbitraryNetwork" }`, `{ type:"ActionPopup" }`, `{ type:"Library", write }`,
  `{ type:"LibraryImport" }`.
- `library` — `getEntries()`, `setRating(entry, rating, changedAt?)`,
  `setStatus(entry, status, changedAt?)`, `importEntries(entries)`, `removeEntry(entry)`.
  Limited to entries the extension is bound or attached to; see *Trackers* above.
  Reads need `Library`, writes `Library` with `write: true`, import/remove `LibraryImport`.
- `convert` — `encodeBase64(str)`, `decodeBase64(str)`. (`btoa`/`atob` are also available.)
- `console` — `log/error/warn/info/debug`.
- global `appdata` — `{ app, version, platform }`.

For full signatures and the data types they use look at `@dion-js/extension-types`.

## Proxy handling
The host runs an HTTP proxy and routes requests that target an extension's proxy path to its `handleProxy(request)`. Implement it only if you need to intercept/rewrite traffic. It **must** return a `ProxyResponse`: `{ type: "response", status, headers, body? }` to answer directly, or `{ type: "redirect", request: ProxyRequest }` to re-issue the request (optionally modified) — a `redirect` forwarding the original request is how you "pass through" unmodified. Get the address to send your own requests through via `network.getProxyAddress()`. It is a stable `proxy://extproxy/<extension id>` URL rather than the listener's `http://` address, since the proxy binds a new port every start: hand it (and URLs built on it) to the client as-is, and the host resolves it to the current port when it loads the URL. The extension's own `fetch` resolves `proxy://` URLs too. `ProxyRequest`/`ProxyResponse` are defined in `@dion-js/runtime-types/extension`.

A `response` body may be a string, a `Uint8Array` (served verbatim — this is how you expose
binary content from containers the client cannot decode itself), or a base64 string with
`bodyEncoding: "base64"`. Serving pages out of a local book looks like:

```ts
import { readFile } from "filesystem";
import { openArchive } from "metadata";
import { getProxyAddress } from "network";

const archive = await openArchive(await readFile(bookPath), bookPath);
const meta = await archive.metadata; // { type: "epub", resources, ... }
const proxy = await getProxyAddress();
// Client-fetchable page URLs pointing back at this extension:
const pages = meta.resources
  .filter((r) => r.mediaType?.startsWith("image/"))
  .map((r) => ({ url: `${proxy}/page?path=${encodeURIComponent(r.path)}`, header: {} }));

async handleProxy(request) {
  const path = new URL(request.uri).searchParams.get("path") ?? "";
  return {
    type: "response",
    status: 200,
    headers: { "Content-Type": ["application/octet-stream"] },
    body: await archive.read(path), // Uint8Array body
  };
}
```

## Key data types (return these)

All defined in `@dion-js/runtime-types/runtime` read the ts types to get the most up to date schema. Tagged unions use a `"type"` discriminant. Below are some notes to pay attention to when implementing your extension:
- `Entry`: `id.uid` must uniquely identify the entry within this extension.
- `EntryDetailed`: `id.uid` must match with the `Entry`.
- `EntryListResult` (from `browse`/`search`): `{ entries: EntryList, settings }`. `settings` are the
  browse settings (filters, sort order, …), owned by the host (one set per browse profile) and
  shared by `browse` and `search`. Return them with **every** browse setting defined, in both
  methods: the host replaces its copy with what you return, so a setting you leave out is dropped.
- `EntryDetailedResult`: Echo back the `settings` you received (or a transformed copy).
- `refresh` (optional on `SourceProvider`): like `detail`, but receives the host's current
  (cached) `EntryDetailed` for the entry, so you can check what changed (e.g. compare episode
  lists or a site timestamp) and fetch only what you need. Return the **complete** updated
  `EntryDetailedResult` — the host replaces its stored entry with it. If you don't implement
  `refresh`, the host falls back to a full `detail` fetch, so it is purely an optimization.
- `Source`: discriminated by `type`: Epub, Pdf, Imagelist, Video, Audio, Paragraphlist
- `SourceResult`: Echo back the `settings` you received (or a transformed copy). The host threads the **same** per-entry `settings` object from `detail` into `source`, so any change you return from `detail` is what `source` receives for that entry. Always echo `settings` back in both return values.
- `Link`:use `header` for auth/referer headers the player must send.

See `@dion-js/runtime-types/runtime`

## Settings & auth (use the `runtime-lib` helpers)
Prefer declaring settings/auth on the `DionExtension` subclass rather than calling the raw
`setting`/`auth` modules. From `@dion-js/runtime-lib` read the types to get the most up to date schema.
- `ExtensionSetting<T>` — typed extension-wide setting with a default and optional `UI`
  (`.setUI(new Slider(0,10,1))`, `new Checkbox()`, `new Dropdown([...])`,
  `new SettingCustomUI(ui)`), `.setVisible()`, `.setLabel()`. Register by listing it in
  `this.settings`; it is shown in the extension settings.
- `defineStoreSetting<T>(id, { default, label?, ui?, visible? })` — a browse setting (shown in the
  browse/search filter UI, e.g. for categories or sort order). List it in `this.searchSettings`,
  then in `browse`/`search` call `const store = this.convertSettingStore(settings)`, read values with
  `this.searchSettings.x.get(store)` and return `settings: store.toMap()`:

  ```ts
  searchSettings = {
    sort: StoreSetting<string>("sort", { default: "new", ui: new Dropdown(SORTS) }),
  };
  async browse(page: number, settings: Record<string, Setting>): Promise<EntryListResult> {
    const store = this.convertSettingStore(settings);
    const sort = this.searchSettings.sort.get(store);
    return { entries: await this.list(page, sort), settings: store.toMap() };
  }
  ```
- `AuthAccount` — `new AuthAccount(domain, authType, async validateFn)`; list in
  `this.accounts`. `validateFn` returns `{ userName?, profilePic? }` when the account is valid and
  `null`/`undefined` when it is not; `{}` counts as valid, so never return it for a missing or rejected login.
  OAuth: `{ type: "OAuth", authorization_url, token_url, client_id, client_secret, scope }`. The app
  redirects to `dion://<domain>/oauth`, which is the redirect URI to register with the provider.
  With `token_url` it runs the code grant with PKCE (`client_secret: null` for public clients);
  with `token_url: null` the implicit grant, whose request names no redirect URI, so the
  provider must have `dion://<domain>/oauth` registered as the client's only one. `getAuthSecret` renews an expired access token with
  its refresh token on its own; extensions never refresh tokens themselves.
- `PeriodicTrigger` (from `@dion-js/runtime-lib/trigger`) — a background job, such as a tracker's
  sync. `new PeriodicTrigger(name, { label, description?, defaultIntervalHours? }, async (job) => ...)`,
  listed in `this.triggers`. It registers the extension setting `job:<name>`; the app shows it
  with a run button and an interval (in hours, 0 = only when started by hand) and runs it in the
  background on that schedule. Report with `await job.progress(status, fraction?)` (fraction 0–1,
  left out while unknown); the last status stays as the run's result, and throwing fails the run.
  It takes no payload and needs no permission to report. Don't add a separate "run now" button:
  a run through `trigger.invoke()` is not tracked as a job.
- `SettingStore` — read/write the per-call `settings` record handed to `detail`/`source` (and,
  via `convertSettingStore`, to `browse`/`search`).
The Settings passed to `detail` and `source` are the same for each entry, they are for per entry settings. Always echo back the `settings` in your return values.

## Custom UI
A `CustomUI` is a declarative, JSON-serializable UI tree that your extension returns for the app to render. You can attach a `CustomUI` anywhere the runtime accepts one. Common use cases include:
- The `UI` field of an `ExtensionSetting`, for specialized setting controls that don’t fit the built-in options.
- The `UI` field of an `EntryDetailed`, to display additional information from the source (such as recommended entries, characters, etc.).
- Custom UI within a `ParagraphList` source.
- Using `Popup` or `Nav` actions to display a custom UI in a modal or fullscreen view.

The runtime renders the UI tree and routes any UI events back to the extension’s `onEvent` method.
Build nodes with the helper functions from `@dion-js/runtime-lib/ui` rather than writing the raw objects — every helper returns the correct tagged-union shape. 
Nodes split into:
- **Leaf**: `Text`, `Timestamp`, `Image`, `Link`, `Spinner`, `EntryCard`,
  `Card(image, top, bottom)`.
- **Container**: `Column(...)`, `Row(...)` — both filter out `undefined`
  children, so `cond ? node : undefined` is the idiomatic conditional.
- **Interactive**: `Button(label, onClick)`, `InlineSetting(id, kind, onCommit)`,
  `Feed(event, data)` (lazy-paginated list), and `Slot(id, child, onMount)`
  (a swappable placeholder).

Buttons carry a `UIAction` built either with `Do(action)` for a one-shot
`Action` (`OpenBrowser`, `TriggerEvent`, `Nav`, `NavEntry`, `Popup`) or with
`SwapContent(targetId, event, data)` to ask the runtime to replace a `Slot`'s
contents. The runtime routes the resulting `EventData` back to the extension's
`onEvent`, which `DionExtension` already implements: `SwapContent`/`FeedUpdate`
events go to entries in `this.regions`, and everything else goes to
`this.triggers`. Prefer the `runtime-lib` abstractions over hand-writing events:
- `SwapRegion<E>` — binds a `Slot` id to a typed map of handlers; `.build()`
  emits the slot (optionally auto-firing an event on mount), `.swap(event, data)`
  returns a typed `UIAction` for buttons, and the handler's return value becomes
  the slot's new content. Annotate handler parameters so TypeScript infers the
  `EventMap`.
- `FeedRegion<D>` — wraps a `Feed` with an `onPage(data, page)` handler that
  returns `{ items, hasNext }`; the runtime requests pages as the user scrolls.
- `Trigger<E>` — a standalone event handler listed in `this.triggers`; use its
  `.trigger(data)` to produce the `EventData`/`UIAction` you attach to a button.

## Build, test, lint
Run inside the extension directory:

```sh
bun install
bun run build          # dion-bundle -> .dist/<name>.dion.js
bun test               # runs src/*.test.ts via bun:test
bun run check-types    # tsc --noEmit
bun run lint           # biome check
bun run format         # biome format --write
```

The test loads the **built** extension through the real native runtime
(`@dion-js/runtime`'s `Adapter` + a `MockManagerClient` from
`@dion-js/extension-test-utils`), so always `bun run build` before `bun test`. The template
`main.test.ts` exercises the full flow: enable → browse → search → detail → source, and
validates shapes with `assertValidEntries` / `assertValidEntry` / `assertValidSource`.

To test a tracker that uses the `library` module, give the extension a `MockLibrary`. It
is an in-memory library that follows the host's rules:
- an older `changedAt` loses
- a status needs one of `library.statuses`
- importing a known entry returns `Exists`
- only bound entries can be removed

Every handler (`getEntries`, `setRating`, `setStatus`, `importEntries`, `removeEntry`) is
a bun mock that you can inspect or replace:

```ts
const library = new MockLibrary();
library.add(entryDetailed, { status: "Current" }); // bound; pass { bound: false } for attached
mockmanager.getClient.mockImplementation((_err, extdata) =>
	new MockExtensionClient(extdata, dist, library).client,
);
// ... run the extension, then:
expect(library.get("some-uid")?.rating).toBe(0.8);
expect(library.setRating.mock.calls[0]?.[3]).toBe("2024-01-01T00:00:00Z"); // changedAt
```

Each `MockExtensionClient` gets its own empty `MockLibrary` (`ext.library`) unless one is
passed in. With the plain `ExtensionClient` from `@dion-js/runtime`, call
`client.setLibrary(...)`; until then every `library` call fails.

## Extension repositories
An extension **repository** is a directory of built extensions plus a generated index. Repo
layout (built from the repo root, not an individual extension):

```
my-repo/
├── package.json          # repo metadata: name, url, description, icon
└── extensions/
    ├── ext-a/            # each is a full extension project (has its own .dist)
    └── ext-b/
```

Build each extension first (`extensions/<name>/.dist/<name>.dion.js`), then from the repo
root run `dion-build-index`. It copies each built file into `.index/<name>.dion.js` and
writes `.index/index.repo.json` (schema `DionRepoIndex`: `repo_index_version: 1`, repo
fields, and `content: [{ path, extdata }]`). The repo `url` is read from the repo
`package.json` (falling back to `git remote get-url origin`). Useful flags:
`--extensions <dir>`, `--out <dir>`, `--repo-pkg <path>`.

## Publishing to a GitHub release
`dion-publish` (run from the repo root, after `dion-build-index`) publishes `.index/` to a
GitHub release via the GitHub Releases API (no `gh` CLI required):

- Ensures the target release tag exists (defaults to `extensions`), creating it if needed.
- Uploads all assets in `.index/` (uploading `index.repo.json` last so consumers never read
  an index referencing missing bundles), replacing existing assets of the same name.
- Prunes stale assets left on the release from removed extensions (disable with `--no-prune`).

Authentication uses `GH_TOKEN` or `GITHUB_TOKEN`. The target repo is resolved from
`--repo <owner/repo>`, `GITHUB_REPOSITORY`, `package.json`, or `git remote origin`.

One-time setup in a repository: `dion-publish --init` writes `.github/workflows/release.yml`
(type-check → build → index → publish on push) and adds a `publish-extensions` script to
`package.json`. Useful flags: `--source <dir>`, `--tag <tag>`, `--title <title>`,
`--notes <text>`, `--repo <owner/repo>`, `--no-prune`, `--dry-run`, `--force`.

## Repository website
`dion-build-site` (run from the repo root, after `dion-build-index`) generates a static
website from `.index/` into `.site/` — a single self-contained `index.html` (search,
media-type filters, NSFW toggle) plus the copied bundles and index, ready for GitHub
Pages. It embeds deep links for the dion app:

- **Add repository**: `dion://repo/add?url=<encoded index.repo.json URL>`
- **Install extension**: `dion://extension/install?url=<encoded .dion.js URL>`

By default the links target the GitHub release asset hosting
(`https://github.com/<owner>/<repo>/releases/download/<tag>/index.repo.json`, tag
defaults to `extensions`), derived from the repo `url` or git remote. Override with
`--index-url <url>` (e.g. when serving `.index/` from Pages or another host); install
URLs are resolved relative to the index URL, exactly like the runtime does. If the app
is not installed, the site shows a fallback dialog with a copyable link.

One-time setup in a repository: `dion-build-site --init` writes
`.github/workflows/site.yml` (build → index → site → deploy to GitHub Pages on push) and
a `build-site` npm script. Enable GitHub Pages with source "GitHub Actions" once in the
repo settings. Useful flags: `--source <dir>`, `--out <dir>`, `--release-tag <tag>`,
`--force`.

## Worked example checklist

When asked to create an extension for a site end-to-end:
1. **Research**: Look at the site, use curl or browser devtools to see: the type of content, the URL patterns, the HTML structure or API endpoints, any auth requirements. Think about how to best expose the content as Extension as good as possible. Think about what settings (extension, entry, browse), auth, and custom UI you might want to expose.
2. **Scaffold**: Run `dion-create` to generate the extension skeleton.
3. **Implement**: Fill in the `browse`, `search`, `detail`, and `source` methods, plus any settings/auth/custom UI. Use `network.fetch` and `parse.parseHtml` to get and parse the content. Use `this.settings` and `this.accounts` to register settings and auth. Use `DionExtension` helpers for settings/auth/custom UI.
4. **Build & test**: Run `bun run build && bun test && bun run check-types && bun run lint`. Fix any errors. If you made any custom UI or special edgecases/functions, write tests for them in `src/main.test.ts`.
