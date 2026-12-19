import type {
	EntryActivity,
	EntryDetailed,
	EntryDetailedResult,
	EntryId,
	EntryListResult,
	EpisodeId,
	Setting,
	Source,
	SourceResult,
} from "@dion-js/runtime-types/runtime";
import { assert, DefaultExtension } from "@dion-js/unit-test-utils/extension";

export default class extends DefaultExtension {
	browse(
		page: number,
		settings: Record<string, Setting>,
	): Promise<EntryListResult> {
		assert(typeof page === "number", "Argument page of browse is not a number");
		assert(
			typeof settings === "object" && settings !== null,
			"Argument settings of browse is not an object",
		);
		return super.browse(page, settings);
	}
	detail(
		entryid: EntryId,
		settings: Record<string, Setting>,
	): Promise<EntryDetailedResult> {
		assert(
			typeof entryid === "object" && typeof entryid.uid === "string",
			"Argument entryid of detail is not a string",
		);
		assert(
			typeof settings === "object" && settings !== null,
			"Argument settings of detail is not an object",
		);
		return super.detail(entryid, settings);
	}

	handleUrl(url: string): Promise<boolean> {
		assert(typeof url === "string", "Argument url of fromUrl is not a string");
		return super.handleUrl(url);
	}

	mapEntry(
		entry: EntryDetailed,
		settings: Record<string, Setting>,
	): Promise<EntryDetailedResult> {
		assert(
			typeof entry === "object" && entry !== null,
			"Argument entry of mapEntry is not an object",
		);
		assert(
			typeof settings === "object" && settings !== null,
			"Argument settings of mapEntry is not an object",
		);
		return super.mapEntry(entry, settings);
	}

	mapSource(
		source: Source,
		epid: EpisodeId,
		settings: Record<string, Setting>,
		entry: EntryDetailed,
	): Promise<SourceResult> {
		assert(
			typeof source === "object" && source !== null,
			"Argument source of mapSource is not an object",
		);
		assert(
			typeof epid === "object" && typeof epid.uid === "string",
			"Argument epid of source is not a string",
		);
		assert(
			typeof settings === "object" && settings !== null,
			"Argument settings of mapSource is not an object",
		);
		assert(
			typeof entry === "object" && typeof entry.id?.uid === "string",
			"Argument entry of mapSource is not an entry",
		);
		return super.mapSource(source, epid, settings, entry);
	}

	onEntryActivity(
		activity: EntryActivity,
		entry: EntryDetailed,
		settings: Record<string, Setting>,
	): Promise<void> {
		assert(
			typeof activity === "object" && activity !== null,
			"Argument activity of onEntryActivity is not an object",
		);
		assert(
			typeof entry === "object" && entry !== null,
			"Argument entry of onEntryActivity is not an object",
		);
		assert(
			typeof settings === "object" && settings !== null,
			"Argument settings of onEntryActivity is not an object",
		);
		return super.onEntryActivity(activity, entry, settings);
	}

	refresh(
		entry: EntryDetailed,
		settings: Record<string, Setting>,
	): Promise<EntryDetailedResult> {
		assert(
			typeof entry === "object" && entry !== null,
			"Argument entry of refresh is not an object",
		);
		assert(
			typeof entry.id === "object" && typeof entry.id.uid === "string",
			"Argument entry of refresh has no id.uid",
		);
		assert(
			Array.isArray(entry.titles),
			"Argument entry of refresh has no titles array",
		);
		assert(
			typeof settings === "object" && settings !== null,
			"Argument settings of refresh is not an object",
		);
		return Promise.resolve({
			entry: {
				...entry,
				titles: [...entry.titles, "refreshed by refresh"],
			},
			settings,
		});
	}

	search(
		page: number,
		filter: string,
		settings: Record<string, Setting>,
	): Promise<EntryListResult> {
		assert(typeof page === "number", "Argument page of search is not a number");
		assert(
			typeof filter === "string",
			"Argument filter of search is not a string",
		);
		assert(
			typeof settings === "object" && settings !== null,
			"Argument settings of search is not an object",
		);
		return super.search(page, filter, settings);
	}

	source(
		epid: EpisodeId,
		settings: Record<string, Setting>,
	): Promise<SourceResult> {
		assert(
			typeof epid === "object" && typeof epid.uid === "string",
			"Argument epid of source is not a string",
		);
		assert(
			typeof settings === "object" && settings !== null,
			"Argument settings of source is not an object",
		);
		return super.source(epid, settings);
	}
}
