export * from "./generated_types.js";
export * as valibot from "./generated_validators.js";
import type {
	EventData,
	EventResult,
	EntryListResult,
	EntryId,
	EntryDetailedResult,
	EpisodeId,
	SourceResult,
	Setting,
	EntryDetailed,
	EntryActivity,
	Source,
	Account,
} from "../dion_runtime";

export interface Extension {
	onEvent(data: EventData): Promise<EventResult | undefined>;
	handleProxy?(request: ProxyRequest): Promise<ProxyResponse>;
	validate(acc: Account): Promise<Account | undefined>;
}

export interface SourceProvider {
	browse(
		page: number,
		settings: Record<string, Setting>,
	): Promise<EntryListResult>;
	search(
		page: number,
		filter: string,
		settings: Record<string, Setting>,
	): Promise<EntryListResult>;
	detail(
		entryid: EntryId,
		settings: Record<string, Setting>,
	): Promise<EntryDetailedResult>;
	/**
	 * Updates an entry the host already holds. Receives the host's current
	 * (cached) entry, so implementations can check what changed and fetch only
	 * what they need; return the complete updated entry. Optional: when not
	 * implemented the host falls back to a full `detail` fetch.
	 */
	refresh?(
		entry: EntryDetailed,
		settings: Record<string, Setting>,
	): Promise<EntryDetailedResult>;
	source(
		epid: EpisodeId,
		settings: Record<string, Setting>,
	): Promise<SourceResult>;
	handleUrl?(url: string): Promise<boolean>;
}

export interface EntryExtension {
	mapEntry?(
		entry: EntryDetailed,
		settings: Record<string, Setting>,
	): Promise<EntryDetailedResult>;
	onEntryActivity?(
		activity: EntryActivity,
		entry: EntryDetailed,
		settings: Record<string, Setting>,
	): Promise<void>;
}

export interface SourceProcessorExtension {
	mapSource(
		source: Source,
		epid: EpisodeId,
		settings: Record<string, Setting>,
		entry: EntryDetailed,
	): Promise<SourceResult>;
}

export interface ProxyRequest {
	method:
		| "GET"
		| "HEAD"
		| "POST"
		| "PUT"
		| "DELETE"
		| "CONNECT"
		| "TRACE"
		| "PATCH";
	uri: string;
	version: 10 | 11 | 2 | 3;
	headers: { [key: string]: string[] };
	body?: string;
}

export type ProxyResponse =
	| {
			type: "redirect";
			request: ProxyRequest;
	  }
	| {
			type: "response";
			status: number;
			headers: { [key: string]: string[] };
			/** Plain UTF-8 text, or raw bytes (served verbatim). */
			body?: string | Uint8Array;
			/**
			 * How to interpret a string `body`. `"base64"` decodes the string
			 * before serving, letting pure-JSON responses carry binary.
			 * Defaults to `"utf8"`; ignored when `body` is a Uint8Array.
			 */
			bodyEncoding?: "utf8" | "base64";
	  }
	| {
			/**
			 * Serve a local file directly from the runtime: the response is
			 * streamed in chunks (never buffered whole) and HTTP `Range`
			 * requests are honored, which video players need for seeking
			 * local files. The path goes through the same storage-permission
			 * checks as the `filesystem` module.
			 */
			type: "file";
			/** Absolute path of the file to serve. */
			path: string;
			/**
			 * Overrides the Content-Type guessed from the file extension.
			 */
			contentType?: string;
	  };
