/// <reference types="bun" />
import { expect, test } from "bun:test";
import {
	MockExtensionClient,
	MockLibrary,
	MockManagerClient,
} from "@dion-js/extension-test-utils";
import { Adapter } from "@dion-js/runtime";
import type { EntryDetailed } from "@dion-js/runtime-types/runtime";
import { join } from "node:path";

function detail(uid: string): EntryDetailed {
	return {
		id: { uid },
		url: `https://example.com/${uid}`,
		titles: [uid],
		author: null,
		ui: null,
		meta: null,
		media_type: "Video",
		status: "Releasing",
		description: "",
		language: "en",
		cover: null,
		episodes: [],
		genres: null,
		rating: null,
		views: null,
		length: null,
	};
}

test("an extension reads and changes the mock library", async () => {
	const dist = join(import.meta.path, "../../.dist");
	const library = new MockLibrary();
	library.statuses = ["Current", "Completed", "Planning"];
	library.add(detail("seeded"), { status: "Current" });
	library.add(detail("attached"), { bound: false });

	const mockmanager = new MockManagerClient(dist);
	const permissions: string[] = [];
	mockmanager.getClient.mockImplementation((_err, extdata) => {
		const ext = new MockExtensionClient(extdata, dist, library);
		ext.requestPermission.mockImplementation((_err, permission) => {
			permissions.push(permission.type);
			return true;
		});
		return ext.client;
	});
	const manager = await Adapter.init(mockmanager.client);
	const ext = (await manager.getExtensions())[0];
	expect(ext).toBeDefined();
	if (!ext) return;
	await ext.setEnabled(true);

	expect(permissions).toContain("Library");
	expect(permissions).toContain("LibraryImport");
	expect(library.setRating.mock.calls[1]?.[3]).toBe("2000-01-01T00:00:00Z");
	expect(library.get("seeded")).toBeUndefined();
	expect(library.get("attached")).toBeDefined();
	expect(library.get("imported")).toMatchObject({
		bound: true,
		status: "Planning",
		progress: 1,
		rating: 0.7,
	});
});

test("library calls fail when the import permission is denied", async () => {
	const dist = join(import.meta.path, "../../.dist");
	const mockmanager = new MockManagerClient(dist);
	mockmanager.getClient.mockImplementation((_err, extdata) => {
		const ext = new MockExtensionClient(extdata, dist);
		ext.library.add(detail("seeded"));
		ext.library.add(detail("attached"), { bound: false });
		ext.requestPermission.mockImplementation(
			(_err, permission) => permission.type !== "LibraryImport",
		);
		return ext.client;
	});
	const manager = await Adapter.init(mockmanager.client);
	const ext = (await manager.getExtensions())[0];
	expect(ext).toBeDefined();
	if (!ext) return;
	expect(ext.setEnabled(true)).rejects.toThrow();
});
