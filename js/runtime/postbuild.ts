import { file } from "bun";

async function main() {
	console.log("Including Types");
	const typefile = file("index.d.ts");
	const data = await typefile.text();
	await typefile.write(
		`import type { AuthCreds, Account, Action, EntryActivity, EntryDetailed, EntryDetailedResult, EntryId, EntryImport, EntryList, EntryListResult, EpisodeId, ExtensionData, ExtensionRepo, ImportResult, LibraryEntry, Permission, RemoteExtensionResult, Setting, SettingKind, SettingValue, Source, SourceResult, StorageUsage, TrackStatus } from "@dion-js/runtime-types/runtime";\n${data}`,
	);
}
main();
