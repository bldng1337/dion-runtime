import { type Mock, mock } from "bun:test";
import type {
	EntryDetailed,
	EntryId,
	EntryImport,
	ImportResult,
	LibraryEntry,
	TrackStatus,
} from "@dion-js/runtime-types/runtime";

const allStatuses: TrackStatus[] = [
	"Current",
	"Completed",
	"Planning",
	"Paused",
	"Dropped",
];

type Stamps = { rating?: number; status?: number };

export class MockLibrary {
	entries: LibraryEntry[] = [];
	/** The statuses the user has a category for. */
	statuses: TrackStatus[] = [...allStatuses];
	private stamps = new Map<string, Stamps>();

	getEntries: Mock<(err: Error | null) => LibraryEntry[]>;
	setRating: Mock<
		(
			err: Error | null,
			entry: EntryId,
			rating: number | null,
			changedAt: string | null,
		) => boolean
	>;
	setStatus: Mock<
		(
			err: Error | null,
			entry: EntryId,
			status: TrackStatus | null,
			changedAt: string | null,
		) => boolean
	>;
	importEntries: Mock<
		(err: Error | null, entries: EntryImport[]) => ImportResult[]
	>;
	removeEntry: Mock<(err: Error | null, entry: EntryId) => boolean>;

	constructor() {
		this.getEntries = mock(() => structuredClone(this.entries));
		this.setRating = mock((_err, id, rating, changedAt) =>
			this.write(id, "rating", changedAt, (entry) => {
				entry.rating = rating;
			}),
		);
		this.setStatus = mock((_err, id, status, changedAt) => {
			if (status !== null && !this.statuses.includes(status)) return false;
			return this.write(id, "status", changedAt, (entry) => {
				entry.status = status;
			});
		});
		this.importEntries = mock((_err, entries) =>
			entries.map((item) => this.importOne(item)),
		);
		this.removeEntry = mock((_err, id) => {
			const index = this.entries.findIndex(
				(entry) => entry.bound && entry.entry.id.uid === id.uid,
			);
			if (index === -1) return false;
			this.entries.splice(index, 1);
			this.stamps.delete(id.uid);
			return true;
		});
	}

	/** Puts an entry in the library, bound to the extension unless told otherwise. */
	add(entry: EntryDetailed, fields: Partial<Omit<LibraryEntry, "entry">> = {}) {
		const added: LibraryEntry = {
			entry,
			settings: {},
			bound: true,
			rating: null,
			note: null,
			status: null,
			progress: 0,
			...fields,
		};
		this.entries.push(added);
		return added;
	}

	get(id: EntryId | string): LibraryEntry | undefined {
		const uid = typeof id === "string" ? id : id.uid;
		return this.entries.find((entry) => entry.entry.id.uid === uid);
	}

	private write(
		id: EntryId,
		field: keyof Stamps,
		changedAt: string | null,
		apply: (entry: LibraryEntry) => void,
	): boolean {
		const entry = this.get(id);
		if (entry === undefined) return false;
		const stamps = this.stamps.get(id.uid) ?? {};
		const at = changedAt === null ? Date.now() : Date.parse(changedAt);
		const last = stamps[field];
		if (changedAt !== null && last !== undefined && at <= last) return false;
		apply(entry);
		stamps[field] = Math.min(at, Date.now());
		this.stamps.set(id.uid, stamps);
		return true;
	}

	private importOne(item: EntryImport): ImportResult {
		const id = item.entry.id;
		if (id.uid === "") return { type: "Failed", id, error: "Entry has no id" };
		if (this.entries.some((e) => e.bound && e.entry.id.uid === id.uid)) {
			return { type: "Exists", id };
		}
		const status = item.status ?? null;
		this.add(item.entry, {
			settings: item.entry_settings ?? {},
			rating:
				item.rating === undefined || item.rating === null
					? null
					: Math.min(Math.max(item.rating, 0), 1),
			status: status !== null && this.statuses.includes(status) ? status : null,
			progress: Math.min(
				Math.max(item.progress ?? 0, 0),
				item.entry.episodes.length,
			),
		});
		return { type: "Added", id };
	}
}
