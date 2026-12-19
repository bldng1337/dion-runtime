import type { EntryDetailed } from "@dion-js/runtime-types/runtime";
import {
	assert,
	assertDeepEqual,
	DefaultExtension,
} from "@dion-js/unit-test-utils/extension";
import {
	getEntries,
	importEntries,
	removeEntry,
	setRating,
	setStatus,
} from "library";

function detail(uid: string, episodes: number): EntryDetailed {
	return {
		id: { uid },
		url: `https://example.com/${uid}`,
		titles: [uid],
		author: null,
		ui: null,
		meta: { "id:mock": uid },
		media_type: "Video",
		status: "Releasing",
		description: "",
		language: "en",
		cover: null,
		episodes: Array.from({ length: episodes }, (_, i) => ({
			id: { uid: `${uid}/${i}` },
			name: `${i}`,
			description: null,
			url: `https://example.com/${uid}/${i}`,
			cover: null,
			timestamp: null,
		})),
		genres: null,
		rating: null,
		views: null,
		length: null,
	};
}

async function rejects(call: () => Promise<unknown>, msg: string) {
	try {
		await call();
	} catch {
		return;
	}
	throw new Error(msg);
}

/** Runs against the library the test seeded with "seeded" and "attached". */
export default class extends DefaultExtension {
	async load() {
		const entries = await getEntries();
		assertDeepEqual(
			["seeded", "attached"],
			entries.map((e) => e.entry.id.uid),
			"getEntries",
		);
		const seeded = { uid: "seeded" };

		assert(await setRating(seeded, 0.5), "a plain rating is applied");
		assert(
			!(await setRating(seeded, 0.9, "2000-01-01T00:00:00Z")),
			"an older rating is refused",
		);
		await rejects(() => setRating(seeded, 2), "a rating above 1 is accepted");
		assert(await setStatus(seeded, "Completed"), "status is applied");
		assert(
			!(await setStatus(seeded, "Dropped")),
			"a status without category is applied",
		);
		assert(
			!(await setRating({ uid: "unknown" }, 1)),
			"an unknown entry is rated",
		);

		const imported = detail("imported", 3);
		const results = await importEntries([
			{ entry: imported, status: "Planning", progress: 1, rating: 0.7 },
			{ entry: detail("", 0) },
		]);
		assertDeepEqual(
			["Added", "Failed"],
			results.map((r) => r.type),
			"importEntries",
		);
		const [again] = await importEntries([{ entry: imported }]);
		assert(again?.type === "Exists", "a repeated import is added");

		assert(
			!(await removeEntry({ uid: "attached" })),
			"an entry bound elsewhere is removed",
		);
		assert(await removeEntry(seeded), "a bound entry is not removed");
	}
}
